"""Compile the upgrade guide's Rust snippets with the matching consumer lockfiles."""
import os
from pathlib import Path
import re
import shutil
import subprocess
import tempfile


ROOT = Path(__file__).resolve().parents[2]
GUIDE = ROOT / "docs/version-compatibility.md"
MODELS = """use sql_orm::prelude::*;

#[derive(Clone, Entity)]
struct User {
    id: i64,
    #[orm(has_many(Post, foreign_key = user_id))]
    posts: Collection<Post>,
}

#[derive(Clone, Entity)]
struct Post {
    id: i64,
    #[orm(foreign_key(entity = User, column = id))]
    user_id: i64,
}

#[derive(DbContext)]
struct AppDb {
    users: DbSet<User>,
    posts: DbSet<Post>,
}

async fn read_posts(db: &AppDb) -> Result<Vec<User>, OrmError> {
"""


def check_example(label, consumer):
    pattern = rf"^\*\*{re.escape(label)}\*\*\n\n```rust\n(.*?)\n```$"
    snippets = re.findall(pattern, GUIDE.read_text(), flags=re.MULTILINE | re.DOTALL)
    if len(snippets) != 1:
        raise SystemExit(f"Expected one Rust example under {label} in {GUIDE.name}")

    # Keep the depth of the real consumer so its relative path dependencies work.
    with tempfile.TemporaryDirectory(dir=ROOT / "examples") as tmp:
        project = Path(tmp)
        shutil.copytree(
            ROOT / "examples" / consumer,
            project,
            dirs_exist_ok=True,
            ignore=shutil.ignore_patterns("target"),
        )
        examples = project / "examples"
        examples.mkdir(exist_ok=True)
        source = MODELS + snippets[0] + "\nOk(users)\n}\nfn main() { let _ = read_posts; }\n"
        (examples / "guide_read.rs").write_text(source)
        env = os.environ.copy()
        env.setdefault("CARGO_TARGET_DIR", str(ROOT / "target"))
        print(f"Checking {GUIDE.name}: {label}", flush=True)
        subprocess.run(
            ["cargo", "check", "--locked", "--example", "guide_read"],
            cwd=project,
            env=env,
            check=True,
        )


if __name__ == "__main__":
    check_example("Published 0.2.0-rc.2", "quickstart")
    check_example("Unreleased on main", "external-mapping")
