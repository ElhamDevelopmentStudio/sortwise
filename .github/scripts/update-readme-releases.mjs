#!/usr/bin/env node
import fs from "node:fs";

const token = process.env.GITHUB_TOKEN;
const repo = process.env.GITHUB_REPOSITORY;
const releaseId = process.env.RELEASE_ID;
const releaseVersion = process.env.RELEASE_VERSION;

if (!token || !repo) {
  console.error("Missing GITHUB_TOKEN or GITHUB_REPOSITORY");
  process.exit(1);
}

const headers = {
  Authorization: `Bearer ${token}`,
  Accept: "application/vnd.github+json",
  "X-GitHub-Api-Version": "2022-11-28",
  "User-Agent": "sortwise-release-bot",
};

async function api(path, options = {}) {
  const res = await fetch(`https://api.github.com${path}`, {
    ...options,
    headers: { ...headers, ...(options.headers || {}) },
  });
  if (!res.ok) {
    const text = await res.text();
    throw new Error(`GitHub API ${res.status} ${path}: ${text}`);
  }
  return res.json();
}

function classifyAsset(asset) {
  const name = asset.name.toLowerCase();
  if (name.endsWith("-setup.exe") || name.endsWith(".exe")) {
    return { os: "Windows (Installer)", label: "Download `.exe`", order: 1 };
  }
  if (name.endsWith(".msi")) {
    return { os: "Windows (MSI)", label: "Download `.msi`", order: 2 };
  }
  if (name.endsWith(".dmg")) {
    return { os: "macOS", label: "Download `.dmg`", order: 3 };
  }
  if (name.endsWith(".appimage")) {
    return { os: "Linux (AppImage)", label: "Download `.AppImage`", order: 4 };
  }
  if (name.endsWith(".deb")) {
    return { os: "Linux (Debian/Ubuntu)", label: "Download `.deb`", order: 5 };
  }
  return null;
}

function formatSize(bytes) {
  if (!bytes) return "";
  const mb = bytes / (1024 * 1024);
  return `${mb.toFixed(1)} MB`;
}

function formatDate(iso) {
  if (!iso) return "";
  return new Date(iso).toISOString().slice(0, 10);
}

function getInstallerAssets(release) {
  return (release.assets || [])
    .map((asset) => {
      const meta = classifyAsset(asset);
      return meta ? { ...meta, asset } : null;
    })
    .filter(Boolean)
    .sort((a, b) => a.order - b.order);
}

function replaceBlock(content, marker, replacement) {
  const start = `<!-- ${marker}:START -->`;
  const end = `<!-- ${marker}:END -->`;
  const startIdx = content.indexOf(start);
  const endIdx = content.indexOf(end);
  if (startIdx === -1 || endIdx === -1) {
    return content;
  }
  return (
    content.slice(0, startIdx + start.length) +
    "\n" +
    replacement.trim() +
    "\n" +
    content.slice(endIdx)
  );
}

async function main() {
  // 1. Verify the draft release actually has at least one uploaded asset before publishing
  if (releaseId) {
    const draft = await api(`/repos/${repo}/releases/${releaseId}`);
    const assets = getInstallerAssets(draft);
    if (assets.length === 0) {
      throw new Error(
        `Draft release ${releaseId} has no installer assets; refusing to publish empty release.`
      );
    }

    // Fetch existing published releases so we can also embed an Older Versions accordion in the GitHub Release body
    const existing = await api(`/repos/${repo}/releases?per_page=30`);
    const olderPublished = existing.filter(
      (r) => !r.draft && !r.prerelease && String(r.id) !== String(releaseId)
    );

    let olderAccordion = "";
    if (olderPublished.length > 0) {
      const rows = olderPublished
        .map((rel) => {
          const links = getInstallerAssets(rel)
            .map((a) => `[${a.os}](${a.asset.browser_download_url})`)
            .join(" · ");
          return `| [${rel.tag_name}](${rel.html_url}) | ${formatDate(rel.published_at)} | ${links || `[View Assets](${rel.html_url})`} |`;
        })
        .join("\n");

      olderAccordion = `\n\n---\n\n<details>\n<summary><strong>Older Versions</strong></summary>\n\n| Version | Released | Direct Installers |\n|---|---|---|\n${rows}\n\n</details>`;
    }

    const cleanBody = (draft.body || "").split("\n\n---\n\n<details>")[0].trim();
    await api(`/repos/${repo}/releases/${releaseId}`, {
      method: "PATCH",
      body: JSON.stringify({
        draft: false,
        make_latest: "true",
        body: `${cleanBody}${olderAccordion}`,
      }),
    });
    console.log(`Published release ${draft.tag_name} with ${assets.length} installer asset(s).`);
  }

  // 2. Sync version in manifests if RELEASE_VERSION was set
  if (releaseVersion) {
    const pkg = JSON.parse(fs.readFileSync("package.json", "utf8"));
    if (pkg.version !== releaseVersion) {
      pkg.version = releaseVersion;
      fs.writeFileSync("package.json", JSON.stringify(pkg, null, 2) + "\n");
    }
    const conf = JSON.parse(fs.readFileSync("src-tauri/tauri.conf.json", "utf8"));
    if (conf.version !== releaseVersion) {
      conf.version = releaseVersion;
      fs.writeFileSync("src-tauri/tauri.conf.json", JSON.stringify(conf, null, 2) + "\n");
    }
    const cargo = fs.readFileSync("src-tauri/Cargo.toml", "utf8");
    const updatedCargo = cargo.replace(/^version\s*=\s*"[^"]+"/m, `version = "${releaseVersion}"`);
    if (updatedCargo !== cargo) {
      fs.writeFileSync("src-tauri/Cargo.toml", updatedCargo);
    }
  }

  // 3. Fetch all published releases and update README.md
  const allReleases = await api(`/repos/${repo}/releases?per_page=50`);
  const published = allReleases.filter((r) => !r.draft && !r.prerelease);
  if (published.length === 0) {
    console.log("No published releases found; skipping README update.");
    return;
  }

  const [latest, ...older] = published;
  const latestAssets = getInstallerAssets(latest);

  const latestRows =
    latestAssets.length > 0
      ? latestAssets
          .map(
            (a) =>
              `| **${a.os}** | [${a.label}](${a.asset.browser_download_url}) | \`${a.asset.name}\` (${formatSize(a.asset.size)}) |`
          )
          .join("\n")
      : `| **All Platforms** | [Download from Release Page](${latest.html_url}) | \`${latest.tag_name}\` |`;

  const latestMd = [
    `**Latest Release:** [${latest.tag_name}](${latest.html_url}) · Released ${formatDate(latest.published_at)}`,
    "",
    "| Platform | Direct Installer | File |",
    "|---|---|---|",
    latestRows,
  ].join("\n");

  let olderMd;
  if (older.length > 0) {
    const olderRows = older
      .map((rel) => {
        const links = getInstallerAssets(rel)
          .map((a) => `[${a.os}](${a.asset.browser_download_url})`)
          .join(" · ");
        return `| [${rel.tag_name}](${rel.html_url}) | ${formatDate(rel.published_at)} | ${links || `[View Assets](${rel.html_url})`} |`;
      })
      .join("\n");
    olderMd = [
      "| Version | Released | Direct Installers |",
      "|---|---|---|",
      olderRows,
    ].join("\n");
  } else {
    olderMd = "_No older versions yet. Previous releases will automatically appear here when new versions are merged to `main`._";
  }

  if (fs.existsSync("README.md")) {
    let readme = fs.readFileSync("README.md", "utf8");
    readme = replaceBlock(readme, "RELEASES:LATEST", latestMd);
    readme = replaceBlock(readme, "RELEASES:OLDER", olderMd);
    fs.writeFileSync("README.md", readme);
    console.log("Updated README.md with latest release and older versions accordion.");
  }
}

main().catch((err) => {
  console.error(err);
  process.exit(1);
});
