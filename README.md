# rst-typ
rST renderer for typst

## Single-PDF experiment

With the local `manual-src` tree, Nushell, and Typst available, build the plugin,
refresh the source and image inventories, and compile the experimental manual:

```sh
just manual
```

`assemble` parses the root document and follows resolved toctree entries in
order, using paths relative to each document. It parses each document once,
reports repeated or circular entries in `messages`, and returns each parsed
document and its diagnostics. The assembly step also annotates renderable
references with `render_link` destinations, using IDs from visible nodes and
the set of assembled documents. `manual.typ` renders these documents and builds a
Typst outline. The shared `macros.rst` is prepended to each parse.

This is a proof of concept, not a faithful manual build. Unknown node types are
rendered by traversing their children, so formatting and content can be lost;
Sphinx features and cross-document links need further rules. Basic tables,
images, external links, and same-document references are supported. Image paths
are resolved relative to the containing document; included files in a different
directory may need more precise source tracking. `just list-source-files` refreshes
both inventories. Unlisted images are shown as missing in the output. Missing
toctree entries and other parser diagnostics are in each
`parsed.diagnostics` array. The document only shows their total. Inspect the
assembly summary without emitting the PDF with:

```sh
typst eval 'query(<assembly-summary>).map(it => it.value)' --in manual.typ
```
