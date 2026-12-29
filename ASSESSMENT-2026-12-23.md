# OpenOffice in the browser: document review and feasibility

> **Historical assessment from 23 December 2026.** This review covers an earlier
> Wayfinder export. The team stopped the proposed source port and built the
> browser editors from Wayfinder’s documents. See the [case study](docs/wayfinder.md),
> [current inputs](README.md#inputs) and [suite roadmap](OPENOFFICE-PARITY-ROADMAP.md).

Date: 23 December 2026. Author: Hart (Primary, read-only from home).

Confidence labels: **observed** = read today in the PDF or the live source; **inferred** = reasoned
from that, or recalled and not re-checked today; **unknown** = not established.

## 1. Short answer

Yes, it can be done, and the proof is the sister codebase: ZetaOffice runs LibreOffice (Writer, Calc,
Impress) inside the browser and can be self-hosted (observed on zetaoffice.net today).

Apache OpenOffice itself has no such port. Its `trunk` contains no WebAssembly build support, no
browser display backend and no tiled-rendering API (observed, section 3). Doing it on OpenOffice
means carrying the whole port.

So the first decision is which codebase to stand on, not whether the idea works (section 6).

**Decision (Lavan, 23 Dec 2026):** this is not to compete with existing browser office suites. It
is a showcase of what Wayfinder can do. That settles the codebase: stay on Apache OpenOffice, where
Wayfinder has already run and no browser port exists.

What the showcase has to prove is the line from Wayfinder's evidence to a working result, not a
finished office suite. Two consequences:

- The section 3 defects matter more, not less. The product name, the leaked pipeline text and the
  missing requirement identifiers are what a viewer sees first, and identifiers are what make the
  line traceable.
- The section 7 experiment is the right size. One document opened and exported in an offline
  browser tab, with each step traceable to Wayfinder findings, is a complete demonstration.

## 2. What was reviewed

| Item | What it is |
| --- | --- |
| Wayfinder PDF | `openoffice`, publication `code-evidence-v3`, 16 chapters, 94 pages, evidence IDs up to E5316 |
| Source | `apache/openoffice`, branch `trunk`, Apache-2.0, last push 23 Dec 2026 13:06 UTC |

Source facts (observed through the GitHub API):

- About 232 MB of C++ and 29 MB of Java source; 182 top-level folders under `main/`.
- Actively maintained: commits today, an Ubuntu 24.04 build container, a Windows 10 MSVC build
  folder, an ICU 74 merge, and a `aoo50x-synced-20261202` tag alongside `AOO4116-GA` and `AOO4121`.
- Display backends under `main/vcl`: `aqua`, `os2`, `unx`, `win`. A headless backend exists at
  `main/vcl/unx/headless` (`SvpSalInstance`).

## 3. Review of the Wayfinder document

### 3.1 What it gets right

- **The specific findings hold up.** Two were checked against live `trunk` and both are exact:
  - `ContentType.java` maps `ImageJPG` to `"image/png"` and `ImagePNG` to `"image/jpeg"` (chapter 14).
  - `mayFollowDocumentLink` in `main/svtools/source/misc/linkpolicy.cxx` returns `true` when there
    is no document to ask (chapter 09).
- **It does not overclaim.** It keeps source behaviour separate from deployment, runtime and test
  results throughout.
- **It keeps conflicts visible.** The `DbTools.java` versus `dbtools2.cxx` / `TKeys.cxx` foreign-key
  disagreement is reported as unresolved rather than smoothed over.
- **Chapters 13 and 14 are usable as they stand.** The proposed tests carry real values and the
  backlog is prioritised.

Two checks is a small sample. It shows the evidence trail is real; it does not grade all 5,300 items.

### 3.2 Defects in the published output

All observed in the PDF.

1. **Wrong product name.** Page 2 calls it a "LibreOffice/OpenOffice-style" platform and page 85
   says "coverage across LibreOffice subsystems". The source is Apache OpenOffice.
2. **Pipeline marker printed.** `<!-- loom:chapter-diagrams-selected -->` appears under the heading
   of all 16 chapters.
3. **"Provenance gap" notices printed in the body.** 13 times; 7 are in chapter 02, where the notice
   sits between every bullet of the capability list.
4. **Every chapter title appears twice** (for example "04 Journeys And State Machines" then
   "04 — Journeys and State Machines").
5. **Citation rendering is inconsistent.** Chapter 06 prints raw link text such as
   `E0313(evidence-E0313.md)`; page 40 has a malformed one, `E3030(evidence-E3030.md]`.
6. **Diagram captions carry the selector's working notes.** They open with "Adds a distinct…" or
   "Shows the strongest…" and run into a long "Limitations:" block. Titles carry unexplained
   numbers ("Capability hierarchy · 873").
7. **Three integration diagrams are too small to read** (pages 46 to 48). One deployment diagram is
   two boxes (page 60).
8. **Odd diagram choices.** The information-model chapter opens with accessibility objects; the
   deployment chapter opens with a test executable's staging folder.
9. **Chapter 04 has no state-machine diagram** despite its title.
10. **Supporting-analysis lists cannot be told apart.** Each chapter lists 16 pages; in chapter 16,
    11 are titled "What the evidence establishes".
11. **Evidence is not in the PDF.** Citations and "Browse the supplied evidence files" cannot be
    followed from the document alone.

### 3.3 Content gaps

- **No numbers.** No size, module count, language split, or files analysed versus files present.
  Chapter 15 declines to give any coverage figure, so a reader cannot tell how much of the 182
  modules the evidence reaches.
- **The same caveat is repeated in almost every paragraph** ("does not establish…"). It is correct,
  but it buries the findings. Stating it once per chapter would do.
- **Chapters 01, 02, 03 and 16 restate the same platform description.**
- **Requirements and tests have no identifiers.** Chapters 12 and 13 are prose, so nothing can be
  traced from a requirement to a test to a later specification.
- **Test code is mixed with product behaviour.** Chapter 10 describes a Python document-test harness
  under runtime operations, and chapter 13 opens with UNO control test scaffolding. The harness
  appears to be `test/aoo-test` in the repository (inferred).

### 3.4 What it already tells us about the browser question

The document was not written to answer this, but these findings bear on it directly:

| Wayfinder finding | Chapter | Why it matters in a browser |
| --- | --- | --- |
| UNO is the dominant, in-process component boundary | 07, 08 | Good: the core is not tied to a network service |
| Display backend is selected at start-up; `svp` and `-headless` exist | 10 | A headless core is the natural first thing to compile |
| Blocking event loop, `SolarMutex`, worker threads, timers | 07, 10 | Browsers forbid blocking the main thread |
| Java report engine, Java wizards, JDBC, HSQLDB, Java script providers | 04, 07, 09, 12, 15 | No Java runtime in a browser |
| Shell execution, printers, plugins, OLE, `unopkg` | 09, 10 | No processes or native devices |
| FTP, SMTP, LDAP, MySQL, WebDAV through curl | 08, 09 | No raw sockets; only browser HTTP |
| User profile, temp files, lock files, autorecovery files | 10 | Needs a virtual file system |
| Accessibility bridges to MSAA, IAccessible2, ATK, Java | 03, 12 | None of these exist in a browser |
| Signatures through NSS or Microsoft Crypto; RSA-SHA1 reported | 07, 09 | Only the NSS path could carry over |
| dmake and gbuild build systems side by side | 10 | The cross-compile has to go through both |

What it does not give, and the port needs: which of the 182 modules Writer alone depends on, size
per module, the list of bundled third-party libraries, and an inventory of threads and modal dialogs.

## 4. What "runs in the browser, works locally" has to mean

The CLOUD Act lets US authorities require a provider under US jurisdiction to hand over data it
holds or controls, wherever it is stored (inferred from general knowledge; not legal advice).
Hosting in a European region of a US provider does not change that.

The design answer is that the provider never holds the documents:

- The application is static files. Anyone can host them, including the customer.
- It installs as an offline web app, so it runs with no network after first load.
- Documents stay on the device: either real local files the user picks, or the browser's private
  file store.
- No telemetry by default. Any sync is optional and encrypted with keys the customer holds.

One limit to state plainly: whoever serves the code can change the code. A browser application is
only as trustworthy as its delivery. Self-hosting, pinned versions and signed bundles reduce this;
they do not remove it.

Browser constraints (inferred, not re-checked today): picking and saving real local files directly
is a Chromium-family feature; other browsers fall back to the private store plus download. Threads
require the site to be served with cross-origin isolation headers.

## 5. What the OpenOffice port would involve

Observed gaps in `trunk`:

- No Emscripten or WebAssembly build support (the only search hit is the stock `config.sub`).
- No browser display backend, and no use of `OffscreenCanvas`.
- No `LibreOfficeKit`-style tiled-rendering API (zero search hits).

Work items, largest first (inferred):

1. **A browser display backend** for VCL: drawing to canvas, keyboard, input methods, clipboard,
   fonts. This is the largest single piece.
2. **Accessibility.** A canvas is invisible to screen readers unless a parallel accessible tree is
   built. This matters for public-sector buyers.
3. **Event loop and threads.** Modal dialogs and the yield loop have to be made to cooperate with
   the browser, most likely by running the whole application off the main thread.
4. **Cross-compiling the tree** and its bundled libraries through both build systems.
5. **Removing or replacing what cannot exist in a browser:** Java features, Base's embedded
   database, shell execution, native printing (use PDF export and browser print), raw-socket
   providers.
6. **File system:** profile, temp, locks and recovery on the browser's private store; bundled fonts.
7. **Size and memory.** Expect a first download in the order of 100 MB or more and a 4 GB memory
   ceiling. This is recalled from the LibreOffice port; OpenOffice is unmeasured.

## 6. The decision: which codebase

| | Apache OpenOffice | LibreOffice |
| --- | --- | --- |
| Licence | Apache-2.0 (observed) | MPL-2.0, file-level copyleft (inferred) |
| Browser port today | None (observed) | Exists; ZetaOffice ships it (observed) |
| Wayfinder documentation | Done | Not done |
| Cost to first working editor | Whole port | Integration and product work |
| Freedom to relicense or close changes | Full | Changed files stay open |

The ZetaOffice page carries a "Collabora Productivity Germany GmbH" copyright (observed), so the
existing browser port sits with an established European vendor. That is either a supplier, a
partner or a competitor, depending on what you want this to be.

If you still fall under your employer's side-project clause, an office suite is squarely their
product territory; your existing rule (private R&D only until the clause is cleared) applies.

## 7. Suggested first proof

One bounded experiment answers most of the unknowns for OpenOffice without building any user
interface:

> Compile the headless OpenOffice core (`svp` backend, Writer only, no Java) to WebAssembly, and
> in a browser tab with the network disconnected, open an `.odt` and export it to PDF.

It tests the build, download size, memory, threads and the file system. If it fails, the full port
is not worth starting. If it passes, the next step is a display backend or a tile-based editor on
top of the same core.

Useful Wayfinder follow-up for that experiment: the module dependency closure for Writer-only,
headless, without Java.

## 8. Not done

- No OpenOffice source was cloned and nothing was built or run.
- Only two Wayfinder findings were checked against source.
- LibreOffice's port internals and size were not re-checked today (its wiki blocked automated
  access); the ZetaOffice product page was read.
- No legal review of the CLOUD Act position or of licence obligations.
