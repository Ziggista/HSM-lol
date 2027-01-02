"""Run KiCad's layout (DRC) and schematic (ERC) checks on every board in this repository.

Usage: python hsm-tools/check_boards.py [text in the project's path ...] [--out FOLDER]
  python hsm-tools/check_boards.py                  every board
  python hsm-tools/check_boards.py hsm-board-v6     only projects with that in their path

Needs KiCad 9 (kicad-cli). Set KICAD_CLI if it isn't found. Checks run side by side on
copies, so the board files are never touched, and with a throwaway KiCad configuration
that uses KiCad's own default library tables, so personal settings don't change results.
Exit code: 0 no errors, 1 errors found, 2 a check could not run.
"""
import argparse, collections, concurrent.futures as cf, glob, json, os, shutil, subprocess, sys, tempfile
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent


def find_cli():
    found = os.environ.get('KICAD_CLI') or shutil.which('kicad-cli')
    if found:
        return Path(found)
    for base in (os.environ.get('LOCALAPPDATA', '') + '/Programs', os.environ.get('ProgramFiles', '')):
        hits = glob.glob(base + '/KiCad/9.*/bin/kicad-cli.exe')
        if hits:
            return Path(sorted(hits)[-1])
    sys.exit('kicad-cli not found: install KiCad 9 or set KICAD_CLI')


def run(cli, env, kind, project, report):
    """One check. Returns (Counter of (severity, type), message if it could not run)."""
    source = project.with_suffix('.kicad_pcb' if kind == 'DRC' else '.kicad_sch')
    args = ['pcb', 'drc', '--schematic-parity'] if kind == 'DRC' else ['sch', 'erc']
    try:
        p = subprocess.run([str(cli), *args, '--severity-all', '--format', 'json', '-o', str(report), str(source)],
                           env=env, cwd=project.parent, capture_output=True, text=True, errors='replace', timeout=600)
    except subprocess.TimeoutExpired:
        return None, 'timed out'
    if p.returncode or not report.exists():
        return None, (p.stderr or p.stdout).strip()[-300:] or f'exit code {p.returncode}'
    d = json.loads(report.read_text(encoding='utf-8'))
    items = []
    if kind == 'DRC':
        for key in ('violations', 'unconnected_items', 'schematic_parity'):
            items += d[key]
    else:
        for sheet in d['sheets']:
            items += sheet['violations']
    return collections.Counter((x['severity'], x['type']) for x in items if not x.get('excluded')), None


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument('only', nargs='*')
    ap.add_argument('--out', type=Path, help='keep the JSON reports in this folder')
    a = ap.parse_args()
    cli = find_cli()
    projects = [p for p in sorted(REPO.rglob('*.kicad_pro'))
                if not a.only or any(t in p.relative_to(REPO).as_posix() for t in a.only)]
    if not projects:
        sys.exit('no matching boards')
    bad = broken = 0
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as tmp:
        tmp = Path(tmp)
        config = tmp / 'config'
        template = next((t for t in (cli.parent.parent / 'share/kicad/template', Path('/usr/share/kicad/template'))
                         if t.is_dir()), None)
        for folder in (config, config / '9.0'):
            folder.mkdir()
            for table in ('fp-lib-table', 'sym-lib-table'):
                if template and (template / table).exists():
                    shutil.copy(template / table, folder)
        env = dict(os.environ, KICAD_CONFIG_HOME=str(config))
        reports = a.out.resolve() if a.out else tmp / 'reports'
        reports.mkdir(parents=True, exist_ok=True)
        jobs = {}
        with cf.ThreadPoolExecutor(min(8, max(1, (os.cpu_count() or 2) // 2))) as pool:
            for p in projects:
                name = p.relative_to(REPO).as_posix().removesuffix('.kicad_pro')
                flat = name.replace('/', '_')
                for kind in ('DRC', 'ERC'):
                    copy = tmp / f'{flat}-{kind}'
                    shutil.copytree(p.parent, copy)
                    jobs[name, kind] = pool.submit(run, cli, env, kind, copy / p.name, reports / f'{flat}-{kind}.json')
            for (name, kind), job in jobs.items():
                count, problem = job.result()
                if problem:
                    broken += 1
                    print(f'{name} {kind}: COULD NOT RUN: {problem}')
                    continue
                errors = sum(n for (sev, _), n in count.items() if sev == 'error')
                bad += bool(errors)
                detail = ', '.join(f'{n} {sev} {t}' for (sev, t), n in count.most_common())
                print(f'{name} {kind}: {errors} errors, {sum(count.values()) - errors} warnings' + (f' ({detail})' if detail else ''))
    return 2 if broken else int(bool(bad))


if __name__ == '__main__':
    sys.exit(main())
