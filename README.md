# Anagrams

Russian anagram search. The page is rendered on the server and hydrated in the browser; matches appear as the search finds them.

## Build

```
bazel build //...
bazel test //...
bazel run //rust/bin/anagrams_server
```

The server listens on `http://0.0.0.0:3000` and reads `dict.utf8`. `--port 0` asks the OS for a free port.

## Search

`GET /` is the page. `GET /api/search` streams newline-delimited JSON (`Content-Type: application/x-ndjson`).

| Parameter | Meaning |
| --- | --- |
| `q` | Letters to use |
| `wmin`, `wmax` | How many words a match may contain (default 1..10) |
| `lmin`, `lmax` | Length of each word (default 1..99) |
| `with` | Words included in every match; their letters are taken out of `q` |
| `dups` | Allow the same word more than once |
| `inc` | Allow matches that do not use every letter |
| `r` | Shuffle seed |

```
{"type":"matches","matches":["кот","кто"]}
{"type":"finished","found":2,"reason":"exhausted"}
```

`reason` is `exhausted`, `timed_out`, or `limit_reached`. A search runs for at most 5 seconds and returns at most 2000 matches.

## Image

`//images/anagrams_server:push` publishes `ghcr.io/chegoryu/anagrams/server`. The image is Linux: build it on Linux, and run it with `bazel run //images/anagrams_server:dev` (port 3000).
