"""The two-letter commands (docs/SERIAL_CLI.md) on an emulated board: one
serial port for the terminal, the other one stands in for USB.  Certificates,
requests and revocation lists are checked by others: Python's cryptography
(OpenSSL inside) and the `openssl` command."""
import datetime
import importlib.util
import os
import pathlib
import subprocess
import time

import pytest
from cryptography import x509
from cryptography.hazmat.primitives import hashes, serialization
from cryptography.hazmat.primitives.asymmetric import ec, rsa
from cryptography.x509.oid import ExtendedKeyUsageOID, NameOID

from device import Device, Terminal, block
from test_emulated import MLDSA, check, clean, generate
from test_keypad import SO, SO_BYTES, USER, boxed, login, no_pin_in, pad

_spec = importlib.util.spec_from_file_location("mldsa_ca", pathlib.Path(__file__).parents[2] / "tools/python/mldsa-ca.py")
pc = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(pc)

MEMORY = 0x38000000, 2496 << 10
FULL = os.environ.get("HSM_MODULES", "rsa") or "none"


def press(d, text):
    """Type on the box's keys, and wait until they are all seen."""
    d.type(text)
    d.reads("")


def set_up(d, t):
    t.type("SU\r")
    for title, text in (("NEW SO PIN", SO), ("REPEAT SO PIN", SO), ("NEW USER PIN", USER), ("REPEAT USER PIN", USER)):
        d.reads(title)
        press(d, text + "\r")
    return t.until("OK\r\n> ")


def log_in(d, t, who="USER"):
    t.type(f"LI {who}\r")
    d.reads("ENTER " + ("SO PIN" if who == "OFFICER" else "USER PIN"))
    press(d, (SO if who == "OFFICER" else USER) + "\r")
    return t.until("user> ", "officer> ")


class Box:
    """A box with its keys, set up, its clock right, and a terminal."""

    def __init__(self, set_it_up=True, clock=True):
        self.d = boxed()
        self.t = Terminal(self.d)
        if clock:
            self.d.button(1)
            self.t.say(time.strftime("CK %Y-%m-%d %H:%M", time.gmtime()))
            self.d.button(0)
        if set_it_up:
            set_up(self.d, self.t)

    def __enter__(self):
        return self.d, self.t

    def __exit__(self, *_):
        self.t.s.close()
        self.d.close()


def request(key, cn, *names):
    b = x509.CertificateSigningRequestBuilder().subject_name(x509.Name([x509.NameAttribute(NameOID.COMMON_NAME, cn)]))
    if names:
        b = b.add_extension(x509.SubjectAlternativeName([x509.DNSName(n) for n in names]), False)
    return b.sign(key, hashes.SHA384()).public_bytes(serialization.Encoding.PEM).decode().strip()


def certificate(out):
    pem = block(out, "CERTIFICATE")
    # Another parser, which prints all of it.
    text = subprocess.run(["openssl", "x509", "-noout", "-text", "-nameopt", "RFC2253"], input=pem, capture_output=True, text=True, check=True).stdout
    return x509.load_pem_x509_certificate(pem.encode()), pem, text


def test_a_whole_ca_with_only_a_terminal():
    with Box() as (d, t):
        log_in(d, t)
        for key in (1, 2):
            t.say(f"GK {key} ML-DSA-87")
        d.button(1)
        root, root_pem, _ = certificate(t.say('RC 1 "CN=Lab root,O=Home,C=AU" 3650 1 http://pki.lab/root.crl http://pki.lab/root.cer'))
        root.verify_directly_issued_by(root)

        csr = block(t.say('MR 2 "CN=Lab issuing CA,O=Home,C=AU"'), "CERTIFICATE REQUEST")
        r = x509.load_pem_x509_csr(csr.encode())
        assert r.is_signature_valid and r.subject.rfc4514_string() == "C=AU,O=Home,CN=Lab issuing CA"
        sub, sub_pem, _ = certificate(t.say(f"SR 1 1825 0\r{csr}"))
        sub.verify_directly_issued_by(root)
        assert sub.public_key().public_bytes_raw() == r.public_key().public_bytes_raw()
        basic = sub.extensions.get_extension_for_class(x509.BasicConstraints)
        assert basic.critical and basic.value == x509.BasicConstraints(True, 0)
        points = sub.extensions.get_extension_for_class(x509.CRLDistributionPoints).value
        assert points[0].full_name[0].value == "http://pki.lab/root.crl"
        assert sub.extensions.get_extension_for_class(x509.AuthorityKeyIdentifier).value.key_identifier \
            == root.extensions.get_extension_for_class(x509.SubjectKeyIdentifier).value.digest
        t.say(f"IC\r{sub_pem}\rhttp://pki.lab/sub.crl\rNONE")

        # Keys of other kinds, as servers and browsers have them today.
        keys = [(ec.generate_private_key(ec.SECP384R1()), "P-384")]
        if "rsa" in FULL.split("+"):
            keys.append((rsa.generate_private_key(65537, 3072), "RSA-3072"))
        for n, (key, kind) in enumerate(keys):
            out = t.say(f"IS 2 SERVER 90\r{request(key, f'www{n}.lab', f'www{n}.lab', 'lab')}")
            assert kind in out
            web, _, text = certificate(out)
            web.verify_directly_issued_by(sub)
            assert web.public_key() == key.public_key()
            names = web.extensions.get_extension_for_class(x509.SubjectAlternativeName).value
            assert names.get_values_for_type(x509.DNSName) == [f"www{n}.lab", "lab"]
            assert list(web.extensions.get_extension_for_class(x509.ExtendedKeyUsage).value) == [ExtendedKeyUsageOID.SERVER_AUTH]
            assert web.extensions.get_extension_for_class(x509.BasicConstraints).value == x509.BasicConstraints(False, None)
            assert "Signature" in text and f"CN=www{n}.lab" in text
            now = datetime.datetime.now(datetime.timezone.utc)
            assert abs(web.not_valid_before_utc - now) < datetime.timedelta(minutes=10)
            assert abs(web.not_valid_after_utc - now - datetime.timedelta(days=90)) < datetime.timedelta(minutes=5)

        serial = f"{web.serial_number:032X}"
        assert serial in t.say("VW ISSUED")
        t.say(f"RV 2 {serial[:10]} KEY REVOKE")
        pem = block(t.say("RL 2 30"), "X509 CRL")
        crl = x509.load_pem_x509_crl(pem.encode())
        assert crl.is_signature_valid(sub.public_key()) and len(crl) == 1
        gone = crl.get_revoked_certificate_by_serial_number(web.serial_number)
        assert gone.extensions.get_extension_for_class(x509.CRLReason).value.reason == x509.ReasonFlags.key_compromise
        number = crl.extensions.get_extension_for_class(x509.CRLNumber).value.crl_number
        subprocess.run(["openssl", "crl", "-noout", "-text"], input=pem, capture_output=True, text=True, check=True)
        again = x509.load_pem_x509_crl(block(t.say("RL 2 30"), "X509 CRL").encode())
        assert again.extensions.get_extension_for_class(x509.CRLNumber).value.crl_number > number

        # All of it is there after a power cut, the clock aside.
        d.button(0)
        d.restart()
        d.switches(keys=True)
        t.until("> ")
        assert "CN=Lab issuing CA" in t.say("LK")
        assert "GK, key 2" in t.say("LG 50")
        assert block(t.say("XC 1"), "CERTIFICATE") == root_pem
        t.refused("RC 1 Lab", "log in first")
        log_in(d, t)
        t.refused("RL 2 30", "clock isn't set")
        no_pin_in(t.seen, USER, SO)
        no_pin_in(d.sent, USER, SO)
        clean(d)


def test_usb_and_the_terminal_take_turns():
    with Box() as (d, t):
        d.select()
        assert login(d) == 0x9000
        # The terminal looks around; USB keeps its login.
        for command in ("ST", "LK", "LG", "HL", "HE"):
            t.say(command)
        public = generate(d, 1, MLDSA)
        d.button(1)
        check(d, 1, MLDSA, public)
        d.button(0)
        assert "PC:  signed, key 1" in t.say("LG")

        log_in(d, t)
        assert d.send(0, 0x20, 0, 0x81)[1] == 0x6985
        # While a command waits for a press, too, and Ctrl-C ends the wait.
        t.type('RC 1 "Lab root" 100 ANY\r')
        d.reads("MAKE ROOT CA?")
        t0 = time.time()
        t.type("\x03")
        assert "NO: cancelled" in t.until("user> ")
        assert time.time() - t0 < 5
        # A question at the terminal doesn't block USB's "no".
        t.type("DK 1\r")
        t.wait_for("Type DELETE")
        assert d.send(0, 0x20, 0, 0x81)[1] == 0x6985
        t.type("\r")
        t.until("user> ")
        t.say("LO")
        # The applet that USB had is back, its login is not.
        assert d.send(0x80, 0x68, 1, MLDSA, b"x")[1] == 0x6982
        assert d.send(0, 0x20, 0, 0x81)[1] == 0x63CA

        # USB goes and comes back while the terminal has the applets.
        log_in(d, t)
        d.replug()
        assert d.send(0, 0xA4, 4, 0, bytes.fromhex("E82B0601040181C31F0201"))[1] == 0x6985
        t.say("LO")
        d.select()
        assert login(d) == 0x9000
        assert d.ok(0x80, 0x54, 0x60, 1) == public.public_bytes_raw()
        clean(d)


def shares_from(d, t, n):
    """Read paper shares off the screen, as their holders do."""
    found = []
    for i in range(1, n + 1):
        d.reads(f"SHARE {i} OF {n}")
        press(d, "\r")
        rows = []
        for key in "\r\r":
            end = time.time() + 10
            while True:
                screen = d.reads("")
                page = [screen[i : i + 16] for i in range(0, 64, 16)]
                if all(len(r.strip()) == 16 and set(r) <= set("0123456789ABCDEF") for r in page) and page != rows:
                    break
                assert time.time() < end, screen
            rows += page
            press(d, key)
        found.append(rows)
    return found


@pytest.mark.skipif(os.environ.get("HSM_APPROVED") == "1", reason="shares in clear aren't given")
def test_a_ca_moves_to_a_second_box_with_paper_shares():
    with Box() as (d, t):
        log_in(d, t, "OFFICER")
        log_in(d, t)
        t.say("GK 3 ML-DSA-65")
        t.type("SP 3 2 PAPER\r")
        d.reads("NEW BACKUP KEY?")
        d.button(1)
        d.reads("SHARE 1 OF 3")
        d.button(0)
        shares = shares_from(d, t, 3)
        t.until("user+officer> ")
        d.button(1)
        root = block(t.say("RC 3 Lab 100 ANY NONE NONE"), "CERTIFICATE")
        backup = block(t.say("BK 3"), "HSM KEY BACKUP")
        d.button(0)
        for s in shares:
            no_pin_in(t.seen, *s)
        path = f"/tmp/hsm-ram-{os.getpid()}"
        ram = d.memory(*MEMORY, path)
        for row in shares[0]:
            assert row.encode() not in ram and bytes.fromhex(row[:14]) not in ram, "a share stayed in memory"

    with Box() as (d, t):
        log_in(d, t, "OFFICER")
        log_in(d, t)
        t.type("RS PAPER\r")
        for i, share in enumerate((shares[2], shares[0]), 1):
            for n, row in enumerate(share, 1):
                d.reads(f"SHARE {i} ROW {n}/8")
                press(d, row + "\r")
        t.until("user+officer> ")
        t.say(f"IK 1\r{backup}")
        t.say(f"IC\r{root}\rNONE\rNONE")
        d.button(1)
        crl = x509.load_pem_x509_crl(block(t.say("RL 1 30"), "X509 CRL").encode())
        assert crl.is_signature_valid(x509.load_pem_x509_certificate(root.encode()).public_key())
        clean(d)


def unpack(out, label, tmp_path):
    (tmp_path / "log").write_text(block(out, label))
    return pc.read_file(tmp_path / "log")


def test_encrypted_shares_for_holders_with_the_pc_tool(tmp_path):
    # An approved-mode box gives no paper shares, and doesn't ask.
    how = "" if os.environ.get("HSM_APPROVED") == "1" else " FILES"
    holders = [pc.ShareKey() for _ in range(3)]
    with Box() as (d, t):
        log_in(d, t, "OFFICER")
        log_in(d, t)
        t.say("GK 1 ML-KEM-1024")
        t.type(f"SP 3 2{how}\r")
        d.reads("NEW BACKUP KEY?")
        d.button(1)
        sealed = []
        for i, h in enumerate(holders, 1):
            t.wait_for(f"Share {i} of 3")
            t.type(pc.as_text(h.public) + "\r")
            out = t.wait_for(f"Share {i + 1} of 3" if i < 3 else "The backup key is set")
            assert pc.fingerprint(h.public).upper() in out
            sealed.append(unpack(out[out.index(f"Share {i} of 3"):], "HSM SHARE", tmp_path))
        t.until("user+officer> ")
        backup = t.say("BK 1")
        plain = [h.open(s) for h, s in zip(holders, sealed)]
        blob = unpack(backup, "HSM KEY BACKUP", tmp_path)
        public, _ = pc.open_backup(pc.combine([plain[0], plain[2]]), blob)

    with Box() as (d, t):
        log_in(d, t, "OFFICER")
        log_in(d, t)
        t.type(f"RS{how}\r")
        out = t.wait_for("-----END HSM SHARE KEY-----")
        board = unpack(out, "HSM SHARE KEY", tmp_path)
        assert pc.fingerprint(board).upper() in out
        d.reads(pc.fingerprint(board).replace(" ", "").upper()[:16])
        t.type(pc.as_text(pc.seal(plain[1], board)) + "\r")
        t.wait_for("1 more to go")
        t.type(pc.as_text(pc.seal(plain[2], board)) + "\r")
        t.until("user+officer> ")
        t.say(f"IK 9\r{pc.as_text(blob)}")
        assert "  9  ML-KEM-1024" in t.say("LK")
        t.say("LO")
        d.select()
        assert login(d) == 0x9000
        assert d.ok(0x80, 0x54, 0x60, 9) == public
        clean(d)


def test_health_and_repair_of_the_copies():
    with Box() as (d, t):
        assert t.say("HL").count("holds a full copy") == 2
        t.refused("RP", "log in first")
        d.switches(keys=True, no_chip_b=True)
        d.restart()
        d.switches(keys=True, no_chip_b=True)
        t.until("> ")
        assert "Backup B       FAULT" in t.say("HL")
        d.switches(keys=True)
        log_in(d, t)
        out = t.say("RP")
        assert out.count("holds a full copy") == 2
        t.refused("OD", "LI OFFICER")
        log_in(d, t, "OFFICER")
        t.refused("OD", "was refused")
        # An empty store is the way out of a broken one.
        t.type("FS\rWIPE\r")
        d.reads("WIPE ALL KEYS?")
        d.button(1)
        t.until("OK\r\n> ")
        d.button(0)
        status = t.say("ST")
        assert "User's PIN     not set" in status and "Officer's PIN  set" in status, status
        t.type("SU\rWIPE\r")
        for title, text in (("ENTER SO PIN", SO), ("NEW USER PIN", USER), ("REPEAT USER PIN", USER)):
            d.reads(title)
            press(d, text + "\r")
        t.until("OK\r\n> ")
        assert "FS" in t.say("LG 50"), "the log outlives it"
        clean(d)


def test_a_wipe_switch_and_a_lost_line():
    with Box() as (d, t):
        log_in(d, t)
        t.type("GK\r")
        t.wait_for("Key number [1]")
        d.switches(keys=True, arm=True)
        assert "ZEROISE" in t.until("user> ")
        d.switches(keys=True)
        # A paste with nobody asking for it is no command.
        t.type("-----BEGIN CERTIFICATE-----\nGK 7\n-----END CERTIFICATE-----\n")
        assert "nothing asked for that" in t.until("first.\r\nuser> ")
        assert "No keys yet" in t.say("LK")
        # A long paste comes through whole at full speed.
        key = ec.generate_private_key(ec.SECP384R1())
        names = [f"host-{i}.a-rather-long-domain-name.example" for i in range(60)]
        out = t.say("VW PASTE\r" + request(key, "many", *names))
        assert out.count("DNS host-") == 60 and "signature good" in out
        clean(d)
