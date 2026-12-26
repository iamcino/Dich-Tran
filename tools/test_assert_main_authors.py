#!/usr/bin/env python3
"""Tests of tools/assert_main_authors.py on throwaway repositories:

    python3 tools/test_assert_main_authors.py
"""
import os
import subprocess
import sys
import tempfile
import unittest

SCRIPT = os.path.join(os.path.dirname(os.path.abspath(__file__)),
                      "assert_main_authors.py")
CINO = ("Cino", "3177672+iamcino@users.noreply.github.com")


def git(cwd, *args, **env):
    full_env = dict(os.environ)
    full_env.update(env)
    return subprocess.run(["git", *args], cwd=cwd,
                          stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                          env=full_env)


def commit_as(cwd, name, email, message, committer=None):
    env = {}
    if committer:
        env = {"GIT_COMMITTER_NAME": committer[0],
               "GIT_COMMITTER_EMAIL": committer[1]}
    proc = git(cwd, "-c", "user.name=%s" % name, "-c", "user.email=%s" % email,
               "-c", "commit.gpgsign=false", "commit", "--allow-empty",
               "--author=%s <%s>" % (name, email), "-m", message, **env)
    assert proc.returncode == 0, proc.stderr.decode("utf-8", errors="replace")
    return sha_of(cwd, "HEAD")


def make_repo():
    tmp = tempfile.mkdtemp(prefix="guard-fixture-")
    proc = git(tmp, "init", "-b", "master", "-q")
    assert proc.returncode == 0, proc.stderr
    commit_as(tmp, *CINO, "base")
    return tmp


def guard(cwd, *args):
    return subprocess.run([sys.executable, SCRIPT, *args], cwd=cwd,
                          stdout=subprocess.PIPE, stderr=subprocess.PIPE)


def sha_of(cwd, rev):
    proc = git(cwd, "rev-parse", rev)
    assert proc.returncode == 0, proc.stderr
    return proc.stdout.decode("utf-8").strip()


class TestAssertMainAuthors(unittest.TestCase):
    def test_owner_private_range_exits_0(self):
        repo = make_repo()
        commit_as(repo, *CINO, "second")
        proc = guard(repo, "%s..HEAD" % sha_of(repo, "HEAD~1"))
        self.assertEqual(proc.returncode, 0, proc.stdout + proc.stderr)

    def test_github_squash_shape_exits_0(self):
        repo = make_repo()
        commit_as(repo, "iamcino", "3177672+iamcino@users.noreply.github.com", "web squash",
                  committer=("GitHub", "noreply@github.com"))
        proc = guard(repo, "%s..HEAD" % sha_of(repo, "HEAD~1"))
        self.assertEqual(proc.returncode, 0, proc.stdout + proc.stderr)

    def test_owner_noreply_exits_0(self):
        # Private email on: GitHub authors web merges with this address.
        for name in ("iamcino", "Cino"):
            with self.subTest(name=name):
                repo = make_repo()
                commit_as(repo, name, "3177672+iamcino@users.noreply.github.com",
                          "web squash", committer=("GitHub", "noreply@github.com"))
                proc = guard(repo, "%s..HEAD" % sha_of(repo, "HEAD~1"))
                self.assertEqual(proc.returncode, 0, proc.stdout + proc.stderr)

    def test_other_account_noreply_exits_1(self):
        for email in ("1+iamcino@users.noreply.github.com",
                      "iamcino@users.noreply.github.com",
                      "3177672+someone@users.noreply.github.com"):
            with self.subTest(email=email):
                repo = make_repo()
                commit_as(repo, "iamcino", email, "not the owner")
                proc = guard(repo, "%s..HEAD" % sha_of(repo, "HEAD~1"))
                self.assertEqual(proc.returncode, 1, proc.stdout + proc.stderr)

    def test_third_email_exits_1_naming_sha(self):
        repo = make_repo()
        bad = commit_as(repo, "Cino", "agent@example.com", "third email")
        proc = guard(repo, "%s..HEAD" % sha_of(repo, "HEAD~1"))
        self.assertEqual(proc.returncode, 1, proc.stdout + proc.stderr)
        self.assertIn(bad.encode("utf-8"), proc.stdout)

    def test_bot_author_exits_1_naming_sha(self):
        repo = make_repo()
        bad = commit_as(repo, "github-actions[bot]",
                        "41898282+github-actions[bot]@users.noreply.github.com",
                        "bot commit")
        proc = guard(repo, "%s..HEAD" % sha_of(repo, "HEAD~1"))
        self.assertEqual(proc.returncode, 1, proc.stdout + proc.stderr)
        self.assertIn(bad.encode("utf-8"), proc.stdout)

    def test_wrong_name_owner_email_exits_1(self):
        repo = make_repo()
        commit_as(repo, "NotCino", CINO[1], "wrong name")
        proc = guard(repo, "%s..HEAD" % sha_of(repo, "HEAD~1"))
        self.assertEqual(proc.returncode, 1, proc.stdout + proc.stderr)

    def test_bogus_range_exits_2(self):
        repo = make_repo()
        proc = guard(repo, "bogus-old..bogus-new")
        self.assertEqual(proc.returncode, 2)

    def test_wrong_usage_exits_2(self):
        repo = make_repo()
        for args in ((), ("HEAD",), ("HEAD~1..HEAD", "extra")):
            with self.subTest(args=args):
                self.assertEqual(guard(repo, *args).returncode, 2)

    def test_empty_range_exits_0_and_prints_the_count(self):
        proc = guard(make_repo(), "HEAD..HEAD")
        self.assertEqual(proc.returncode, 0, proc.stdout + proc.stderr)
        self.assertIn(b"0 commit(s)", proc.stdout)

    def test_foreign_author_with_owner_or_web_committer_exits_1(self):
        for committer in (CINO, ("GitHub", "noreply@github.com")):
            with self.subTest(committer=committer):
                repo = make_repo()
                bad = commit_as(repo, "Someone", "someone@example.com", "foreign", committer=committer)
                proc = guard(repo, "%s..HEAD" % sha_of(repo, "HEAD~1"))
                self.assertEqual(proc.returncode, 1, proc.stdout + proc.stderr)
                self.assertIn(bad.encode("utf-8"), proc.stdout)

    def test_personal_addresses_are_rejected_and_redacted(self):
        repo = make_repo()
        address = "private@example.org"
        commit_as(repo, "Cino", address, "personal")
        proc = guard(repo, "HEAD~1..HEAD")
        self.assertEqual(proc.returncode, 1)
        self.assertNotIn(address.encode(), proc.stdout + proc.stderr)

    def test_merge_introducing_foreign_author_exits_1_naming_sha(self):
        repo = make_repo()
        base = sha_of(repo, "HEAD")
        git(repo, "checkout", "-q", "-b", "side")
        bad = commit_as(repo, "Agent", "agent@example.com", "foreign side")
        git(repo, "checkout", "-q", "master")
        commit_as(repo, *CINO, "main work")
        proc = git(repo, "-c", "user.name=Cino",
                   "-c", "user.email=%s" % CINO[1],
                   "-c", "commit.gpgsign=false",
                   "merge", "-q", "--no-ff", "side", "-m", "merge side")
        assert proc.returncode == 0, proc.stderr.decode("utf-8", errors="replace")
        proc = guard(repo, "%s..HEAD" % base)
        self.assertEqual(proc.returncode, 1, proc.stdout + proc.stderr)
        self.assertIn(bad.encode("utf-8"), proc.stdout)

    def test_wrong_committer_exits_1_naming_sha(self):
        repo = make_repo()
        bad = commit_as(repo, *CINO, "owner author, foreign committer",
                        committer=("Agent", "agent@example.com"))
        proc = guard(repo, "%s..HEAD" % sha_of(repo, "HEAD~1"))
        self.assertEqual(proc.returncode, 1, proc.stdout + proc.stderr)
        self.assertIn(bad.encode("utf-8"), proc.stdout)

    def test_owner_and_web_flow_exit_0(self):
        repo = make_repo()
        commit_as(repo, *CINO, "owner both")
        proc = guard(repo, "%s..HEAD" % sha_of(repo, "HEAD~1"))
        self.assertEqual(proc.returncode, 0, proc.stdout + proc.stderr)
        repo = make_repo()
        commit_as(repo, "iamcino", "3177672+iamcino@users.noreply.github.com", "web squash",
                  committer=("GitHub", "noreply@github.com"))
        proc = guard(repo, "%s..HEAD" % sha_of(repo, "HEAD~1"))
        self.assertEqual(proc.returncode, 0, proc.stdout + proc.stderr)


if __name__ == "__main__":
    unittest.main(verbosity=2)
