# Third-Party Notices

ForgeCue is an independent, clean-room Rust + native frontend project inspired by and designed for feature parity with Gitify. ForgeCue is not affiliated with, endorsed by, or an official project of the Gitify authors or GitHub.

## Upstream Reference Attribution

### Gitify
- **Repository:** https://github.com/gitify-app/gitify
- **License:** MIT License
- **Audited Reference:** `v8.4.0` / `main` commit `aa557ac1a11c21ff7a1bebf132156082030444bd` (audited 2026-12-24)
- **Usage:** Functional specification, API interaction semantics, forge adapter capability matrix, filter/grouping rules, and configuration compatibility. All ForgeCue Rust Core, CLI, FFI, and native macOS Swift code is newly authored.

```text
The MIT License (MIT)

Copyright (c) 2015-2024 Emmanouil Konstantinidis

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## Rust & Swift Dependencies

All Rust crate dependencies are tracked in `Cargo.lock` and audited via `deny.toml` (`cargo deny check licenses`).
Swift package dependencies (if any) are declared in `bindings/swift/Package.swift` and `apps/macos/Package.swift`.
