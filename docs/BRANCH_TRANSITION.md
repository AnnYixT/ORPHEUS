# Repository branches

The default development branch is `main` (renamed from `rust`). Fresh clones check out the native Rust server workspace, and new pull requests should target `main`.

| Ref | Purpose | Clone / Checkout command |
| --- | --- | --- |
| `main` | Native Rust server, Web 3D Scene Viewer, and Lua 5.4 Workshop/Mod workspace. Target for active development and pull requests. | `git clone --branch main https://github.com/leafall903/ORPHEUS.git` |
| `archive/python` (tag) | Archived Python reference server with legacy launchers, extractors, and reference tests. | `git checkout archive/python` |
| `archive/*` (tags) | Backup tags created for all retired feature and legacy branches prior to cleanup. | `git tag -l 'archive/*'` |

To update an existing clone's remote default pointer after switching the GitHub default branch to `main`, run `git remote set-head origin -a`. This preserves the upstreams configured for existing local branches.

Run `git ls-remote --symref origin HEAD refs/heads/main` to verify the remote default branch. See [docs/STATE.md](STATE.md) for current gameplay and original-client evidence.
