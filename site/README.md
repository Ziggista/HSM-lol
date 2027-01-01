# Website

The project's front page, published at <https://ziggista.github.io/HSM-lol/>: what the box is in plain English, drawings, and a directory of the documents. The [firmware picker](../firmware-picker/README.md) is one step behind it, at [/firmware-picker/](https://ziggista.github.io/HSM-lol/firmware-picker/).

| Path | Contents |
| --- | --- |
| `index.html` | The front page. Edit it directly. The drawings are SVG inside it |
| `make-site.sh` | Puts the front page and the picker together, and stops if the front page links to a document that has gone. GitHub runs it before publishing |

Try a change: `site/make-site.sh /tmp/site && python3 -m http.server -d /tmp/site`, then open <http://localhost:8000>. Merging to `main` publishes it within a few minutes.

**Keep these true when the project moves on:** the yellow notice that no box has been built, "How far along it is", and the small labels in the directory.

Old links to the picker, such as `/HSM-lol/#v3-bench-rsa`, are sent on to it.
