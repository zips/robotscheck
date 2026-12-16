# robotscheck

[![CI](https://github.com/zips/robotscheck/actions/workflows/ci.yml/badge.svg)](https://github.com/zips/robotscheck/actions/workflows/ci.yml)

Ask a `robots.txt` file whether a crawler may fetch a URL, and see which line decided it.

One wrong `Disallow` can hide a whole site from search, and many sites now also want to say yes or no to AI crawlers such as GPTBot and ClaudeBot. robotscheck reads the file the way the standard ([RFC 9309](https://www.rfc-editor.org/rfc/rfc9309)) says crawlers must, so you can test a change before it goes live. Rust, no dependencies, one small binary.

```console
$ robotscheck robots.txt /blog https://example.com/private/plan.html --all
allowed  Googlebot        /blog  (no rule matches)
allowed  Bingbot          /blog  (no rule matches)
allowed  Applebot         /blog  (no rule matches)
BLOCKED  GPTBot           /blog  (line 6: Disallow: /)
allowed  ChatGPT-User     /blog  (no rule matches)
allowed  ClaudeBot        /blog  (no rule matches)
allowed  PerplexityBot    /blog  (no rule matches)
allowed  CCBot            /blog  (no rule matches)
allowed  Google-Extended  /blog  (no rule matches)
BLOCKED  Googlebot        /private/plan.html  (line 2: Disallow: /private/)
...
```

## Install

```bash
cargo install --git https://github.com/zips/robotscheck
```

## Use

```bash
robotscheck robots.txt /pricing                    # rules for all crawlers (the * group)
robotscheck robots.txt /pricing --agent Googlebot  # one crawler; repeat --agent for more
robotscheck robots.txt /pricing /blog --all        # the search and AI crawlers listed above
curl -s https://example.com/robots.txt | robotscheck - /pricing --all
```

A full URL or a bare path both work; only the path and query string are tested.

| Exit code | Meaning |
| --- | --- |
| 0 | Everything checked is allowed |
| 1 | At least one check is blocked |
| 2 | The file could not be read, or the arguments were wrong |

That makes it usable as a CI check: fail the build if a deploy would block the home page.

## How it decides

- A crawler follows the group that names it. Only if no group names it does the `*` group apply. A named group does not inherit the `*` rules.
- Groups for the same crawler are merged.
- Among the rules that match a path, the longest one wins. If an `Allow` and a `Disallow` are the same length, `Allow` wins.
- `*` matches any run of characters and a final `$` matches the end of the URL.
- If nothing matches, the path is allowed. An empty `Disallow:` blocks nothing.
- Crawler names are compared without regard to case, and a version is ignored: `Googlebot/2.1` is `googlebot`.

## Limits

- It tests the rules you give it. It does not fetch anything, and it cannot tell you whether a crawler obeys robots.txt.
- Paths are compared as written. `%7E` and `~` are not treated as the same character.
- `Crawl-delay` and `Sitemap` lines are ignored.
- The `--all` list is a fixed set of well-known crawler names. Use `--agent` for any other.

## Develop

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

MIT licensed.
