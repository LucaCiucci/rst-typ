
[private]
default:
    @just --list
    @exit 1

build:
    cargo build --release --target wasm32-unknown-unknown;
    #cp ./target/wasm32-unknown-unknown/release/bob_typ.wasm ./typst-package


# Refresh both inventories used by the experimental manual.
list-source-files:
    #!/usr/bin/env nu
    let root = 'manual-src' | path expand --no-symlink
    glob 'manual-src/**/*.{rst,txt}'
        | path relative-to $root
        | sort
        | save -f sources.yaml
    glob 'manual-src/**/*'
        | where {|p| ($p | path type) == 'file' and (($p | path parse | get extension | str lowercase) in [png jpg jpeg gif svg]) }
        | path relative-to $root
        | sort
        | save -f images.yaml

manual: build list-source-files
    time typst compile manual.typ manual.pdf # --timings out.json
