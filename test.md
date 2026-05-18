# `README.md`

Drop this into the project root as `README.md`. Swap `YOUR-GH-USERNAME` for your GitHub handle (two places, near the bottom).

```markdown
# kvick

**A minimal, fast multiple sequence alignment editor.**

`kvick` reads, writes, and edits multiple sequence alignments in the six
formats biologists actually exchange — FASTA, PHYLIP, NEXUS, CLUSTAL, MSF,
and MASE — in a small native window that stays responsive on alignments
with thousands of sequences and tens of thousands of columns.

Written in Rust with [egui](https://github.com/emilk/egui).

---

## Features

### File formats

| Format  | Read | Write | Extensions                              |
|---------|:----:|:-----:|-----------------------------------------|
| FASTA   |  ✅  |  ✅   | `.fa` `.fasta` `.fna` `.faa`            |
| PHYLIP  |  ✅  |  ✅   | `.phy` `.phylip` (strict + relaxed, interleaved + sequential) |
| NEXUS   |  ✅  |  ✅   | `.nex` `.nexus` `.nxs`                  |
| CLUSTAL |  ✅  |  ✅   | `.aln` `.clw` `.clustal`                |
| MSF     |  ✅  |  ✅   | `.msf`                                  |
| MASE    |  ✅  |  ✅   | `.mase`                                 |

Format is auto-detected from extension first, file content second.
Save As… picks the format from the extension you choose.

### Editing

- **In-place editing** — type any residue letter to insert at the cursor;
  the rest of the row shifts right.
- **Insert gap** — Space inserts a `-` at the cursor in every selected row.
- **Delete columns** — Del removes the selected columns.
- **Backspace** — deletes one character to the left of the cursor.
- **Rectangular selection** — click and drag to select a block of cells.
- **Arrow keys** to move the cursor.
- **Undo** — every edit (insert, delete, rename, row reorder) is undoable
  with **⌘Z**.

### Sequence operations

- **Rename a sequence** — double-click the name, or press **F2** on a
  selected row. A modal dialog with a clearly visible text field and a
  yellow row highlight prevents accidental renames.
- **Reorder rows** — click and drag a sequence name in the left column to
  move it to a new position. A blue insertion line shows the drop target.
- **Copy as FASTA** — **⌘C** copies the current selection to the
  clipboard as FASTA (sequence names + the selected residue block).

### View

- **Frozen name column and ruler** — names and column numbers stay visible
  as you scroll.
- **Consensus row** — bottom row marked with `*` in columns where every
  sequence has the same residue (gaps and ambiguous codes count as
  non-conserved).
- **Residue coloring** — sensible nucleotide and protein color schemes,
  no configuration required.
- **Resizable cells** — View → Cell size to zoom in or out.
- **Virtualized rendering** — only the visible portion of the alignment
  is painted, so large alignments stay smooth.

### Find

- **⌘F** opens a find dialog. Type a residue pattern and Enter to jump
  to the next match; the matching block is selected and centered in view.

### Drag and drop

- Drop any supported alignment file onto the window to open it.

---

## Keyboard shortcuts

| Shortcut       | Action                                  |
|----------------|-----------------------------------------|
| **⌘O**         | Open alignment                          |
| **⌘S**         | Save As…                                |
| **⌘C**         | Copy selection as FASTA                 |
| **⌘Z**         | Undo                                    |
| **⌘F**         | Find                                    |
| **F2**         | Rename selected sequence                |
| **Space**      | Insert gap column at cursor             |
| **Del**        | Delete selected columns                 |
| **Backspace**  | Delete one column to the left           |
| **Arrows**     | Move cursor                             |
| **Enter** *(in dialogs)* | Confirm                       |
| **Esc** *(in dialogs)*   | Cancel                        |

---

## Installing the released app (macOS)

1. Download the latest `kvick.zip` from the
   [Releases](https://github.com/YOUR-GH-USERNAME/kvick/releases) page.
2. Unzip it. Drag `kvick.app` into your **Applications** folder.
3. The first time you open it, macOS Gatekeeper will say:

   > "kvick" cannot be opened because it is from an unidentified developer.

   This is normal for apps not distributed through the Mac App Store.
   To bypass it:

   - **Right-click** (or Ctrl-click) `kvick.app` in Finder → **Open**
   - Click **Open** in the confirmation dialog.

   After this once, kvick will launch normally on every subsequent
   double-click.

4. If macOS instead says kvick is *"damaged and can't be opened"*, the
   quarantine flag was set when the file was downloaded. Clear it once:

   ```bash
   xattr -dr com.apple.quarantine /Applications/kvick.app
   ```

That's it.

---

## Building from source

### Requirements

- **Rust 1.76 or newer** — install from [rustup.rs](https://rustup.rs).
- **macOS 12 or newer** for the precompiled bundle. Building on Linux
  or Windows also works (just `cargo run`).

### Run from source

```bash
git clone https://github.com/YOUR-GH-USERNAME/kvick.git
cd kvick
cargo run --release
```

The first build takes a couple of minutes. After that, `cargo run`
incrementally rebuilds in seconds.

### Build a macOS `.app` bundle

```bash
cargo install cargo-bundle
cargo bundle --release
```

The resulting bundle is at:

```
target/release/bundle/osx/kvick.app
```

You can double-click it from Finder or drag it into `/Applications`.

### Build a universal (Apple Silicon + Intel) binary

```bash
rustup target add aarch64-apple-darwin x86_64-apple-darwin
cargo build --release --target aarch64-apple-darwin
cargo build --release --target x86_64-apple-darwin

mkdir -p target/release-universal
lipo -create -output target/release-universal/kvick \
    target/aarch64-apple-darwin/release/kvick \
    target/x86_64-apple-darwin/release/kvick
```

---

## Project layout

```
kvick/
├── Cargo.toml
├── assets/             # Icon (PNG and .icns)
└── src/
    ├── main.rs         # Entry point
    ├── model.rs        # Alignment, Sequence, Selection, EditOp
    ├── io.rs           # All format readers and writers
    ├── view.rs         # Colors and small drawing helpers
    └── app.rs          # AlignApp, drawing, eframe::App impl
```

---

## License

MIT.

---

## Acknowledgements

Built with [egui](https://github.com/emilk/egui),
[eframe](https://github.com/emilk/egui/tree/master/crates/eframe),
[rfd](https://github.com/PolyMeilex/rfd), and
[arboard](https://github.com/1Password/arboard).

Inspired by [Seaview](https://doua.prabi.fr/software/seaview),
[AliView](https://github.com/AliView/AliView), and Jalview.
```

## A couple of optional polish steps

If you want the README to look even friendlier on GitHub:

### 1. A screenshot

Add a screenshot at the top — right under the one-line description. Take a screenshot of kvick (Cmd-Shift-4, drag, drop the PNG into the repo root as `screenshot.png`), then add this line right after the description:

```markdown
![kvick screenshot](screenshot.png)
```

### 2. Badges

Below the title, you can add a couple of badges:

```markdown
![macOS](https://img.shields.io/badge/macOS-12%2B-blue)
![Rust](https://img.shields.io/badge/Rust-1.76%2B-orange)
![License](https://img.shields.io/badge/license-MIT-green)
```

### 3. A short example file in `examples/`

If you ship a tiny `examples/demo.fasta` (say 10 sequences × 80 columns), people can drop it onto kvick immediately to see something working. Mention it in the README:

```markdown
A small demo alignment is included at `examples/demo.fasta`. Drag it
onto the kvick window to try it.
```

That's the full README. Save it, commit it, push it, and the next person to land on your repo will know exactly what kvick is, how to use it, and how to build it.