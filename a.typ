#import "@preview/uniwarn:0.1.1": warning

#let p = plugin("target/wasm32-unknown-unknown/release/rst_typ.wasm")


//#read("a.rst").slice(184, 213)

#let sources = {
  let sources = (:)
  for p in yaml("sources.yaml") {
    sources.insert(p, read("manual-src/" + p))
  }
  sources
}

#let src = read("manual-src/macros.rst", encoding: none) + bytes("\n\n") + read("manual-src/index.rst", encoding: none)
#let other-docs = (
  "aaa.rst": "aa a aaaa aa a"
) + sources;
#let j = json(p.parse(src, bytes(json.encode(other-docs))))

#for d in j.diagnostics {
  warning(d.type + ":" + d.message)

  let color = (
    "ERROR": red,
    "WARNING": orange,
  ).at(d.type, default: blue)

  block(fill: color.transparentize(80%), width: 100%, inset: 0.5em, stroke: color, radius: 0.25em)[
    #text(fill: color, d.type): #d.message

    #str(src).split("\n").at(d.line - 1)
  ]
}

#let rules = (
  "docinfo": (c, ..) => [],
  "comment": (c, ..) => [],
  "target": (c, ..) => [#box() #label(c.attributes.refid)],
  "section": (c, render-child) => c.children.map(render-child).join(),
  "title": (c, render-child) => heading(c.children.map(render-child).join()),
  "problematic": (c, render-child) => {
    warning("problematic: " + json.encode(c))
    set text(fill: black)
    box(fill: red, outset: 3pt, c.children.map(render-child).join())
  },
  "#text": (c, ..) => [#c.text],
  "compound": (c, render-child) => c.children.map(render-child).join(),
  "compact_paragraph": (c, render-child) => [#c.children.map(render-child).join()],
  "bullet_list": (c, render-child) => list(..c.children.map(render-child)),
  "list_item": (c, render-child) => list.item(c.children.map(render-child).join()),
  "reference": (c, render-child) => c.children.map(render-child).join(),
  "paragraph": (c, render-child) => [#c.children.map(render-child).join() #parbreak()],
  "substitution_definition": (c, render-child) => [],
)

#link(<doc-title>)[link]

#let render-child(c) = rules.at(c.type)(c, render-child)

#j.document.children.map(render-child).join()

#raw(lang: "yaml", yaml.encode(j))
