**English** · [Español](medicion.es.md)

# How we measure

`medidor.exe` opens each reader with a sample document and watches the screen through Desktop Duplication. The clock starts when the reader is launched and stops at the first frame where the page **can be read**. Nothing reported by the reader itself is used.

## What counts as readable

The first page of every measured document carries the same pattern. All three parts must be on screen:

- a magenta block, to locate the page and learn its zoom;
- fifteen bars, 2 points wide, that can be told apart;
- strokes where the line with the total goes.

An empty window, a loading indicator or a blurry preview do not stop the clock. The time when the block was first seen is saved separately.

## Method

- Precision is one screen frame: 16.7 ms at 60 Hz.
- Every opening is a new process, with the file already in the Windows cache.
- The order of the readers rotates on every run.
- The first run is reported separately, since it may include loading the program from disk.
- Readers that are already open are skipped. Edge is measured with a temporary profile of its own.
- With 20 runs or more, the table adds the 95th percentile (P95).
- Every opening is saved, including failures and their reason. After two failures in a row, that reader is no longer measured.

`--detalle` also reports when the page stops changing and the peak private memory of the reader and its child processes.

## Usage

Put `medidor.exe` next to `pidi.exe`, close your PDF readers, run it and leave the computer alone.

| Option | Meaning |
|---|---|
| `--corridas 8` | Runs per reader and document |
| `--completo` | All five documents, 21 runs |
| `--detalle` | Also measure the final page and memory |
| `--cuadros` | Save what the detector saw, as images |
| `--documento file.pdf` | Measure another document. It must carry the pattern; can be repeated |
| `--solo Name` | Only readers whose name contains this text |
| `--lector "Name=C:\path\reader.exe\|options"` | Add a reader; can be repeated |

Results are saved to `resultados/`: `resumen.md`, `medidas.csv` and Pidi's own `marcas-*.jsonl`. The tool speaks Spanish.

## Limitations

- Each reader opens at its own window size. The zoom is reported so you can tell when they differ.
- Opening with a cold file cache, or with the reader already running, is not measured yet.
- The detector still has to be checked against a recording.
