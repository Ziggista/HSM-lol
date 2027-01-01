# Firmware picker

The web page that offers ready-built firmware for board versions 3 and 5, published at <https://ziggista.github.io/HSM-lol/firmware-picker/>, one step behind the [front page](../site/README.md).

**Lab use only.** No image has run on a real board yet, only in emulators.

| Path | Contents |
| --- | --- |
| `index.html`, `v3.webp`, `v5.webp` | The page, copied from `picker/` on the `firmware` branch. Change it there |
| `images/` | The images as ZIP files, with their list, test results and checksums. `images/index.json` names the commit they were built from |
| `make-site.sh` | Checks the images and adds the licence notices. `site/make-site.sh` runs it before publishing |

## Publish new images

1. On `firmware`, build and test them: [docs/MODULES.md](https://github.com/Ziggista/HSM-lol/blob/firmware/docs/MODULES.md).
2. Replace `images/` and the page here with the new ones, all from the same build.
3. Try it: `site/make-site.sh /tmp/site && python3 -m http.server -d /tmp/site`, then open <http://localhost:8000/firmware-picker/>
4. Merge to `main`. GitHub publishes it within a few minutes.

Each set adds about 25 MB to the repository for good, so publish finished sets only.
