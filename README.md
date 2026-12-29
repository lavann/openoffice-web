# Hart Office

**[Open Hart Office at office.harten.io](https://office.harten.io/)**

Hart Office brings two OpenDocument editors to the browser. Use **Calc** for
spreadsheets and **Writer** for text documents. You can open, edit and save
files without uploading them. Your documents stay on your device.

We built Hart Office to see how quickly a team could modernise a large
application once it understood how the original worked. **Wayfinder** analysed
Apache OpenOffice and produced a specification and documentation. Hart, our AI
agent, used those documents to build the editors. We checked the results by
reopening files in Apache OpenOffice.

| [Open Calc](https://office.harten.io/apps/calc/) | [Open Writer](https://office.harten.io/apps/writer/) |
| --- | --- |
| ![Calc showing quarterly sales, a £600 variance and a linked chart](docs/screenshots/calc.png) | ![Writer showing the Field notes from Stockholm example with an editable table](docs/screenshots/writer.png) |
| Choose **Demo → Build** or open an ODS file. [Calc guide](calc/README.md) | Choose **Example** or open an ODT file. [Writer guide](writer/README.md) |

## The experiment

Once the documents were available, Hart built the first working spreadsheet
in **51 minutes**. Wayfinder’s earlier analysis, documentation and specification
of the whole suite took **61 hours 43 minutes** of machine time across three stages.

[Read the case study](docs/wayfinder.md) · [See the OpenOffice checks](docs/verification.md) · [Read the changelog](CHANGELOG.md)

Calc and Writer cover selected workflows. The [Calc roadmap](ROADMAP.md) records
compatibility limits. The [suite roadmap](OPENOFFICE-PARITY-ROADMAP.md) covers
further work on both editors and plans for Draw, Impress, Math and Base.

## Inputs

- [Wayfinder specification](wayfinder/harten-specification-92a64fb4f39849a4838b45d5a722b19c.pdf) — the primary product reference, 104 pages.
- [Wayfinder documentation](wayfinder/harten-documentation-92a64fb4f39849a4838b45d5a722b19c.pdf) — workflows, diagrams and a linked appendix of 256 analyses, 1,093 pages.

## Run it locally

Open the standalone [Calc HTML](calc/dist/calc.html) or [Writer HTML](writer/dist/writer.html)
from a checkout. To build the editors or serve the suite yourself, follow the
[Calc build](calc/README.md#build), [Writer build](writer/README.md#build) or
[demo container guide](demo/README.md).

## Licence

Copyright 2026 Harten Technologies. The software uses the [Apache License 2.0](LICENSE).
Harten Technologies reserves all rights to the two Wayfinder PDFs, which are excluded
from the software licence. Apache OpenOffice is a trademark of the Apache Software
Foundation. This independent project has no affiliation with or endorsement from
the Foundation. See [NOTICE](NOTICE).
