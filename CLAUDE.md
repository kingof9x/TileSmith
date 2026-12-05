# Claude Code notes

## Secrets in commands

Commands approved with "Yes, and don't ask again" are saved word for word in
`.claude/settings.local.json`, including any password, API key or token in them.

- Never put a password, API key or token directly in a command. Read it from an
  environment variable (e.g. `$API_TOKEN`) or a file that git ignores instead.
- If a command can't avoid containing a secret, stop and warn me before running
  it, and remind me not to choose "don't ask again" for it.
- Never commit `.claude/settings.local.json` (it is in `.gitignore`).

<!-- github-workflow:start (same in all kingof9x repos; edit the template, not here) -->
## GitHub workflow (follow this every time)

Callum tests and merges. You write the code and open the pull request (PR).
He is not a git expert, so keep his side to: open the PR, test the build, merge.

1. **Branch.** Work on a branch named `claude/<short-topic>`. Never commit or push to `main`,
   never force-push, never merge a PR, never delete branches or tags.
2. **One PR per task, opened early.** Push the branch and open the PR straight away, before the
   build finishes. Fill in the PR template (What changed / How to test / What you should see /
   Notes and risks) in plain language. If `gh pr create` fails, use the REST API
   (`gh api repos/kingof9x/TileSmith/pulls -X POST ...`). If you can't open it, give this exact link:
   `https://github.com/kingof9x/TileSmith/compare/main...BRANCH?expand=1`
3. **Keep every PR mergeable.** Don't rebase or force-push a branch that is already pushed;
   bring it up to date by merging `main` into it.
   - Before handing off, merge the latest `main` into the branch and check that GitHub shows the
     PR as mergeable (`gh api repos/kingof9x/TileSmith/pulls/N --jq .mergeable_state` is not `dirty`).
     Fix any conflict first; never hand off a PR that can't be merged.
   - When one of your PRs here is merged, check your other open PRs in this repo straight away and
     update any that now conflict or are out of date. Say which ones need re-testing.
   - Before starting new work, check whether it would change the same parts of the same files as
     one of your open PRs. If so, tell Callum before starting and suggest one of: a separate PR
     updated after the first merges; waiting until the first merges; or adding it to the same PR.
     Don't stack a PR on another unmerged PR's branch (squash merging makes that conflict).
4. **Links for everything the test steps mention.** If a test step says to open, run or download a
   specific file, link it in the PR description (or a comment): a view link and a raw download link,
   pinned to the commit (`https://github.com/kingof9x/TileSmith/blob/<sha>/<path>` and
   `https://github.com/kingof9x/TileSmith/raw/<sha>/<path>`). For anything from outside the repo
   (a tool, driver, firmware, sample file), link its official download page. Put any command to run
   in a code block he can copy. Never write "download X" or "run Y" without the link.
5. **Wait for the test build.** Every PR is built automatically. The top of the PR description
   shows ⏳ Building, then ✅ with direct download links (also posted as a 🧪 Test builds comment).
   Don't tell Callum to test until it shows ✅. If the build fails, fix it before handing off.
6. **Hand off the same way every time.** End with:
   - the PR link
   - the Actions link for the branch: `https://github.com/kingof9x/TileSmith/actions?query=branch%3ABRANCH`
   - the direct download link(s) from the PR (or say it's still building, with the Actions link),
     plus links for any other file the test steps mention (rule 4)
   - 2–5 numbered test steps, ending with what he should see if it works
7. **Releases are Callum's.** He publishes them from Actions → Build and release → Run workflow
   (version box: `next` = last release + 1, a number, or empty for a test build only).
   Don't create releases or tags yourself, and don't bump version numbers for a release.
8. **Shared files.** The Build and release workflow, `.github/workflows/pr-test-builds.yml` and
   `.github/pull_request_template.md` are the same across all his repos. Don't change them unless
   he asks; say so if a task seems to need it.

If anything here can't be done (no push access, the PR can't be opened, the build is red),
say so plainly at once rather than at the end.
<!-- github-workflow:end -->
