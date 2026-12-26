#!/usr/bin/env python3
"""Author guard: every commit that reaches main is Cino's.

    python3 tools/assert_main_authors.py origin/main..HEAD

Run it on exactly the range that is about to be pushed to main; CI runs it again after
the push. Commits that come in through a merge count too. The author must be one of
Cino's identities below. The committer must be one as well, or GitHub itself, which
signs the squash merges and edits made on the web.

Exit codes: 0 all commits are Cino's (the count is printed, also when it is 0),
1 some are not and each SHA is named, 2 wrong usage or a git error.
"""
import subprocess
import sys

# GitHub signs web merges with this address while the account hides its email.
# The number is the account id, so no other account can have it.
OWNER_NOREPLY = "3177672+iamcino@users.noreply.github.com"
OWNER_IDENTITIES = {(name, OWNER_NOREPLY) for name in ("Cino", "iamcino")}
# Accepted as a committer only, so the author still has to be Cino.
WEB_FLOW_COMMITTER = ("GitHub", "noreply@github.com")


def author_ok(name, email):
    return (name, email) in OWNER_IDENTITIES


def committer_ok(name, email):
    return (name, email) in OWNER_IDENTITIES or (name, email) == WEB_FLOW_COMMITTER


USAGE = "usage: assert_main_authors.py <old>..<new>"


def git_log(range_expr):
    proc = subprocess.run(
        ["git", "log", range_expr, "--format=%H%x00%an%x00%ae%x00%cn%x00%ce%x1e"],
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
    )
    return proc.returncode, proc.stdout, proc.stderr


def main(argv):
    if len(argv) != 2 or argv[1] in ("-h", "--help"):
        print(USAGE, file=sys.stderr)
        return 2
    range_expr = argv[1]
    if ".." not in range_expr:
        print("error: range must look like <old>..<new>", file=sys.stderr)
        print(USAGE, file=sys.stderr)
        return 2
    try:
        code, out, err = git_log(range_expr)
    except OSError as exc:
        print("error: cannot run git: %s" % exc, file=sys.stderr)
        return 2
    if code != 0:
        sys.stderr.write(err.decode("utf-8", errors="replace"))
        print("error: git log failed for range %s" % range_expr, file=sys.stderr)
        return 2
    try:
        text = out.decode("utf-8")
    except UnicodeDecodeError as exc:
        print("error: git output is not valid UTF-8: %s" % exc, file=sys.stderr)
        return 2
    commits = []
    for record in text.split("\x1e"):
        record = record.strip()
        if not record:
            continue
        parts = record.split("\x00")
        if len(parts) != 5:
            print("error: cannot parse git log output", file=sys.stderr)
            return 2
        commits.append(parts)
    offenders = [
        (sha, name, email, cname, cemail)
        for (sha, name, email, cname, cemail) in commits
        if not author_ok(name, email) or not committer_ok(cname, cemail)
    ]
    if offenders:
        for sha, name, email, cname, cemail in offenders:
            print("foreign author or committer: %s (identity redacted)" % sha)
        return 1
    print("clean: %d commit(s) in range %s, all owner-authored"
          % (len(commits), range_expr))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
