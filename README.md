# tut-search

Rust CLI for searching plain text, CSV/TSV tables, DOCX Word documents, and XLSX/XLS spreadsheets.

## Features

- Searches every non-empty cell by default in table and document formats.
- Prints coordinates for table/document matches, for example `B7`.
- Supports case-insensitive search by default and `:c` to toggle case sensitivity.
- Preserves paginated results with `:n`/`:next`, `:n N`, and `:n all`.
- Supports `<query> :s N`, `<query> :s all`, and the standalone `:s` command.
- CSV and TSV are parsed as records, including quoted CSV fields.
- XLSX/XLS uses the first worksheet.

## Usage

```bash
tut-search <path-to-file> [search-query]
tut-search --help
tut-search -h
```

Supported extensions are `.csv`, `.tsv`, `.docx`, `.xlsx`, and `.xls`. Files with other extensions are read as UTF-8-compatible plain text.

## Interactive commands

- `<text>`: search the whole document, using the current page size.
- `<text> :s N` or `<text> :s all`: override the first result page size.
- `:n` or `:next`: show the next page.
- `:n N` or `:n all`: show N or all remaining results.
- `:s N` or `:s all`: change the default page size.
- `:range A1:C10` or `:r A1:C10`: search a rectangular table range.
- `:range all`: restore the whole-table search range.
- `:rows 2-8`: restrict the row range while preserving the column range.
- `:cols B:D`: restrict the column range while preserving the row range.
- `:p [N|all]`: preview loaded cells/lines.
- `:c` or `:case`: toggle case sensitivity.
- `:i` or `:info`: print file statistics.
- `:o <path>`: open another file.
- `:h` or `:help`: show command help.
- `:q` or `:exit`: quit.

For plain text, each line is treated as column `A`, so matches are printed as `A<line>`. DOCX paragraphs and table cells are represented as searchable cells.

## Build and test

```bash
cargo test
cargo build --release
```

The release executable is written to `target/release/tut-search.exe` on Windows.
