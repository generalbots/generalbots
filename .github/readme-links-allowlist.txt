# URLs that cannot be verified from CI with curl.
# Keep this list short and document why each entry is here.
#
# npmjs.com answers automated curl requests with a Cloudflare 403 challenge.
https://www.npmjs.com/package/docx-wasm
#
# Dynamic shields.io endpoints intermittently stall automated requests; static
# shields badges elsewhere in the READMEs are still checked.
https://img.shields.io/github/contributors/generalbots/generalbots?style=flat
https://img.shields.io/github/issues/generalbots/generalbots
https://img.shields.io/github/last-commit/generalbots/generalbots
https://img.shields.io/github/stars/generalbots/generalbots?style=flat
https://img.shields.io/npm/dm/docx-wasm.svg
https://img.shields.io/npm/v/docx-wasm.svg
# docs.rs redirects this legacy badge to a dynamic shields.io endpoint.
https://docs.rs/pdf-extract/badge.svg
