"""Build the web menu from the GitHub guide and keep repository links usable."""
from pathlib import Path, PurePosixPath
import re
import subprocess
from urllib.parse import quote, urlsplit, urlunsplit

from markdown.extensions import Extension
from markdown.treeprocessors import Treeprocessor
from mkdocs.exceptions import PluginError


ROOT = Path(__file__).resolve().parents[1]
DOCS = ROOT / "docs"


class RepositoryLinks(Extension):
    def __init__(self, tracked, repo_url):
        super().__init__()
        self.tracked = tracked
        self.repo_url = repo_url
        self.source = DOCS

    def extendMarkdown(self, md):
        links = self

        class Resolve(Treeprocessor):
            def run(self, root):
                for anchor in root.iter("a"):
                    url = urlsplit(anchor.get("href", ""))
                    if url.scheme or url.netloc or not url.path.startswith("../"):
                        continue
                    dest = (links.source.parent / url.path).resolve()
                    if dest.is_relative_to(DOCS):
                        continue
                    if not dest.is_relative_to(ROOT):
                        raise PluginError(f"Link outside repository: {url.path}")
                    path = dest.relative_to(ROOT).as_posix()
                    if path not in links.tracked:
                        raise PluginError(f"Missing repository file in {links.source.name}: {path}")
                    remote = f"{links.repo_url}/blob/main/{quote(path)}"
                    anchor.set("href", remote + urlunsplit(("", "", "", url.query, url.fragment)))

        md.treeprocessors.register(Resolve(md), "repository_links", 2)


def on_config(config):
    tracked = subprocess.check_output(["git", "ls-files", "-z"], cwd=ROOT).decode().split("\0")
    config.markdown_extensions.append(RepositoryLinks(set(tracked), config.repo_url.rstrip("/")))
    menu = [{"Home": "README.md"}]
    for line in (DOCS / "README.md").read_text().splitlines():
        if line.startswith("## "):
            section = []
            menu.append({line[3:]: section})
        elif match := re.fullmatch(r"- \[([^\]]+)\]\(([^)]+\.md)\)", line):
            section.append({match[1]: match[2]})
    config.nav = menu
    return config


def on_files(files, config):
    links = next(ext for ext in config.markdown_extensions if isinstance(ext, RepositoryLinks))
    for file in list(files):
        if file.src_dir == config.docs_dir and str(PurePosixPath("docs", file.src_uri)) not in links.tracked:
            files.remove(file)
    return files


def on_page_markdown(markdown, page, config, files):
    links = next(ext for ext in config.markdown_extensions if isinstance(ext, RepositoryLinks))
    links.source = Path(page.file.abs_src_path)
    # Rustdoc fence attributes are not language identifiers in Python-Markdown.
    return re.sub(r"(?m)^(`{3,})rust,ignore$", r"\1rust", markdown)
