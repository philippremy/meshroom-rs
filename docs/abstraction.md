# Better abstractions

A read through all of the code, looking for structure that would make it shorter and easier to maintain, and prepare a C API. These are proposals, nothing is built yet. The [details](agents/abstraction/README.md) say for each what the code would look like, what it saves and what could go wrong.

**The result:** about 4,700 of 138,900 lines can go, more than half of them in the programs, which become 15 % shorter. The algorithms themselves are rarely there twice. What repeats is everything around them.

## Most worth doing

| What | Effect |
| --- | --- |
| **Options as a struct.** Each program lists its options once, with their types. Now each is declared over five lines and then looked up by its name as text | 1,900 lines fewer, and a misspelt option no longer compiles. Tried on three programs: the help stays the same |
| **One way to run a program:** threads, progress, errors | 320 lines fewer. `--maxCoresAvailable` then works everywhere |
| **One image type** instead of about 14 | 250 lines fewer, and the best single step towards a C API |
| **Reading and writing scenes in one way** | 210 lines fewer, and errors always name the file |
| **One safe way to write files.** Many are written in place now, so a crash leaves half a file, even of a project | 70 lines fewer, and a bug fixed |
| **Small helpers for the interface:** menu entries, text, choices | 185 lines fewer, for a day's work or less |

## Worth doing for other reasons

- **Our own GPU crate.** The general parts of the depth map code (choosing a GPU, buffers, splitting long work) move into `av-gpu`. It saves nothing at first, but the next GPU algorithm needs no copy of them.
- **Whole steps as library functions.** Meshing, depth maps, HDR and image processing are put together inside the programs. A C API can only offer them once they are moved into the crates. That moves about 2,900 lines.
- **Safer types in Meshroom.** With links, statuses and the open project as proper types, ten of the known bugs could not have been written.

## Not worth doing

- One common description for all scene formats: their defaults differ on purpose.
- Automatic derivatives for the lens models: 300 lines fewer, but other results in the last digits, and slower.
- Joining filters, homographies or rotations that look alike: they round differently, as upstream does.
