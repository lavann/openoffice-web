# From Wayfinder to Hart Office

[Hart Office](../README.md) · [Build log](build-log.md) · [Verification](verification.md)

How much of an existing application does a team need to understand before it
can deliver the first useful workflow on a new platform? We tested that question
with Apache OpenOffice and a browser.

## Why we ran the experiment

Understanding an existing application can be one of the most time-consuming aspects of
modernisation.

Complex applications have often evolved over decades, through successive engineering teams,
changing business requirements and multiple generations of technology. Understanding how they
work, the business rules they implement and how they interact with other systems requires
considerable investigation.

Much of that investigation falls to an organisation's most experienced engineers. These are also
some of its scarcest resources and the people best placed to work with customers, challenge
requirements, shape the architecture and lead delivery.

At Harten Technologies, we specialise in application modernisation. We built **Wayfinder**
because we wanted to give our engineers that understanding much sooner.

Wayfinder examines the existing application, reconstructs its behaviour and business rules, and
identifies the relationships between its components and other systems. Engineers can examine the
findings, trace them back to the implementation and establish what still needs to be resolved
with the customer.

We use Wayfinder in our own consultancy work and make it available to enterprise engineering
teams and delivery partners.

## The inputs

Wayfinder examined 8,698,234 lines of Apache OpenOffice source in 33,086 paths.
Between 26 November and 2 December 2026 it analysed the application, documented it
and produced a specification.

| Wayfinder stage (26 November to 2 December 2026) | Elapsed |
| --- | --- |
| Analysis, including planning: 8,698,234 source lines in 33,086 paths | 14 h 58 min |
| Documentation | 7 h 38 min |
| Application specification | 39 h 07 min |
| Total | 61 h 43 min |

These stages ran asynchronously. The [run log](build-log.md#wayfinder-run)
includes setup, recovery and waiting within each stage. The total excludes gaps
between stages and measures machine time across the whole suite.

The [current PDFs](../README.md#inputs) were refreshed on 29 December.
The 104-page specification is the primary product reference. The documentation
contains diagrams and links to 256 detailed analyses. Some early observations in
the [23 December assessment](../ASSESSMENT-2026-12-23.md) refer to an older export.

## The implementation brief

An early attempt to compile the original code stopped after 44 minutes.
[The build log](build-log.md#stopped-port) records the failed builds. Lavan then
asked Hart, the AI agent, to start with Calc and follow three rules.

1. Derive the application’s behaviour from the two Wayfinder documents.
2. Use Apache OpenOffice and its source only to verify the result.
3. Target WebAssembly in a browser and keep the documents on the user’s device.

The OpenDocument standard supplied the file format and function definitions.
Official Calc documentation helped clarify user workflows.
[The evidence map](verification.md#evidence-map) connects requirements to tests.

## What happened

On 23 December the first working spreadsheet took 51 minutes, including compiler
time. Adding undo and formatting-preserving save took another 1 hour 49 minutes.
Everyday editing took about 40 minutes, followed by about 45 minutes to preserve
formatting after structural edits. These figures describe the original session.
The [build log](build-log.md) separates each section and its prompts.

![The original Calc demo with 100,000 order lines](demo-100k.png)

*The 23 December interface. See the [current Calc guide](../calc/README.md)
for the toolbar and editing workflow.*

The first comparison against OpenOffice found 232 formula differences.
Subsequent checks caught save defects that would have been easy to miss by
looking only at the browser. For example, a currency style could display
correctly in the browser while OpenOffice reopened the number as General.
Matching the stored ODS value type to the format fixed the discrepancy.

On 28 December work expanded to larger sheets, analysis and formula coverage.
On 29 December the team added Writer, editing controls for Calc formats and
conditional rules, and a chart wizard. The [changelog](../CHANGELOG.md)
records the releases and the [suite roadmap](../OPENOFFICE-PARITY-ROADMAP.md)
shows what remains.

## How to interpret the results

The experiment shows that an agent could use Wayfinder’s account of an
application to build specific workflows on another platform. It also shows
where independent tests mattered. One workbook accounts for most of the
formula comparisons, and Writer’s pagination and review coverage are still
limited. The timings describe this project and exclude the time to build
Wayfinder and Hart themselves.

## The prompts

These are the operator's messages exactly as typed, spelling included.

Setting the direction, five messages in six minutes (14:16 to 14:22):

> i;m not asking you tyo build from source code. but from the docuementation and the specification that wayfinder has done the esam qustion from those two docuemnts can we build it

> you and i decide the target. we could do web assembly - highly performant that runs in brwoser. it's to show the art of the possilbe

> why do you need them. do calc first use those two documents

> you could use the source code as vlaidation right

> as you always have access to code. so like wayfinder is rapid application understanding and usng agentic ai to move quickly

The prompt that produced the first working spreadsheet, 51 minutes later:

> the rule is use those two files and only source code as validation not source code for everything

The prompt that produced undo and formatting-preserving save, verified in OpenOffice, 1 hour
49 minutes later:

> a push towards full cal, this shows what wayfinder can do and the output fed into an agent with minimal prompts from the operator, we have a a quickly built application that runs locally on a machine even if it is served on a website

The prompt that produced everyday editing (copy, fill, move, sort, rows and columns), about 40
minutes later:

> ok cool. move to next piece4

The agent also had both Wayfinder documents and standing instructions on how to
work and report. The [original build log](build-log.md) records the full prompt
counts, including questions and the follow-up request to fix saving after edits.

## Publications and reference source

- **Documentation** — publication `code-evidence-v3` for `openoffice`.
- **Specification** — publication `v9-atelier-specification-manifest/v2` for `openoffice`.
- **Validation source** — [Apache OpenOffice at 19f6143](https://github.com/apache/openoffice/tree/19f6143912e9a1abfb022a8a274c3440ff0d3c68),
  checked on 23 December 2026.
