# Releases and deployment

How a change reaches the VPS, and what the **Operator** sets up by hand once (spec #1, US 106–109).

## How a release works

The `Release` workflow (`.github/workflows/release.yml`) runs on every push to `main`:

1. **Release PR.** release-please reads the conventional commits since the last release and keeps a PR open
   ("chore(main): release X.Y.Z") that bumps `[workspace.package] version` in `Cargo.toml` and `Cargo.lock` and updates
   `CHANGELOG.md`. While the version is 0.x, `feat:` bumps the minor and `fix:` the patch; a breaking change (`feat!:`)
   bumps the minor too.
2. **Merge the release PR.** That creates the tag `vX.Y.Z` and the GitHub Release.
3. **Image.** The workflow builds the Docker image, refuses to publish it if Trivy finds a fixable HIGH/CRITICAL
   vulnerability, and pushes `ghcr.io/underdos/ai-video-generator:X.Y.Z` and `:latest`. BuildKit attaches SLSA build
   provenance to the image. Two CycloneDX SBOMs go on the GitHub Release: `sbom-image.cdx.json` (the image's packages) and
   `sbom-crates.cdx.json` (the Rust crates from `Cargo.lock`). Signed GitHub attestations are added too where GitHub
   offers them (see [Attestations](#attestations)).
4. **Approval.** The deploy job waits for the Operator to approve the `production` environment (Actions → the run →
   "Review deployments").
5. **Deploy.** The job connects over SSH and runs `deploy/deploy.sh X.Y.Z` on the VPS. The script sets `APP_TAG=X.Y.Z` in
   `.env`, runs `docker compose pull && docker compose up -d`, and polls `/health` inside the app container for up to
   2 minutes until it reports `"status":"ok"` and version `X.Y.Z`.
6. **Rollback.** If the pull fails or the health check doesn't pass, the script puts the previous tag back and deploys
   it again, then fails the job so the Operator sees it. If the rollback is unhealthy too, the job fails with exit code 2
   and the studio may be down.

The app's `MASTER_KEY` never enters GitHub. It exists only in `app.env` on the VPS (ADR-0005).

### Re-deploying or rolling back by hand

Actions → Release → "Run workflow" on `main`, with the version to deploy (e.g. `1.3.2`, no `v`). Its image must already be
in GHCR. The run skips release-please and the image build and goes straight to the approval and deploy. On the VPS
itself, `DEPLOY_DIR=/opt/ai-video-generator bash deploy.sh 1.3.2` does the same.

## One-time Operator setup

Nothing below can be done from the repository. Do it once, before merging the first release PR.

### 1. Repository settings

- **Settings → Actions → General → Workflow permissions:** tick "Allow GitHub Actions to create and approve pull
  requests". release-please can't open its PR otherwise.
- **Optional: `RELEASE_PLEASE_TOKEN` repository secret.** A PR opened with the default `GITHUB_TOKEN` doesn't trigger
  other workflows, so CI and Security don't run on the release PR (and can't satisfy required status checks). To get
  them, create a fine-grained personal access token for this repository only with *Contents: read and write* and
  *Pull requests: read and write*, and save it as the repository secret `RELEASE_PLEASE_TOKEN`. Without it, the
  workflow falls back to `GITHUB_TOKEN`.

### 2. The `production` environment

**Settings → Environments → New environment** named exactly `production`:

- **Required reviewers:** the Operator. Untick "Prevent self-review" if the Operator also merges the release PR, or the
  deploy can never be approved.
- **Deployment branches and tags:** "Selected branches and tags", add `main`. Only runs from `main` may deploy.
- **Environment secrets** (not repository secrets):

  | Secret | Value |
  |---|---|
  | `SSH_HOST` | VPS hostname or IP |
  | `SSH_USER` | the deploy user on the VPS (see below) |
  | `SSH_PRIVATE_KEY` | private half of a key pair made only for deploys: `ssh-keygen -t ed25519 -N '' -C deploy -f deploy_key` |
  | `SSH_KNOWN_HOSTS` | the VPS host key line(s): `ssh-keyscan -t ed25519 <host>`. Check the fingerprint against the VPS console (`ssh-keygen -lf /etc/ssh/ssh_host_ed25519_key.pub`) |
  | `SSH_PORT` | optional, default 22 |

Do **not** add `MASTER_KEY`, `DATABASE_URL`, or any provider API key to GitHub. Provider keys are entered in the studio UI,
and so is the Claude subscription token (below).

### 3. The VPS

Any Linux VPS with no GPU. As root:

1. Install Docker Engine with the compose plugin (`docker compose version` must work).
2. Create the deploy user and let it run Docker: `useradd -m -s /bin/bash deploy && usermod -aG docker deploy`. Put the
   deploy key's public half in `/home/deploy/.ssh/authorized_keys`. (Docker group membership is root-equivalent: use
   this key for nothing else.)
3. Open ports 80 and 443 (TCP, and UDP 443 for HTTP/3), and point the domain's DNS A/AAAA record at the VPS. Caddy gets
   the HTTPS certificate on first start.
4. Create the deploy directory, owned by the deploy user:

   ```sh
   install -d -o deploy -g deploy /opt/ai-video-generator
   cd /opt/ai-video-generator
   # From this repository: deploy/docker-compose.yml and deploy/Caddyfile
   curl -fsSLO https://raw.githubusercontent.com/underdos/ai-video-generator/main/deploy/docker-compose.yml   # or scp them
   curl -fsSLO https://raw.githubusercontent.com/underdos/ai-video-generator/main/deploy/Caddyfile
   pg_password=$(openssl rand -hex 24)
   echo "DOMAIN=studio.example.com" > .env
   umask 077
   printf 'POSTGRES_PASSWORD=%s\n' "$pg_password" > db.env
   printf 'DATABASE_URL=postgres://postgres:%s@db:5432/ai_video_generator\nMASTER_KEY=%s\n' \
     "$pg_password" "$(openssl rand -hex 32)" > app.env
   chown deploy:deploy .env db.env app.env docker-compose.yml Caddyfile
   ```

   (While the repository is private, `raw.githubusercontent.com` needs a token: copy the two files with `scp` instead.)

5. **Back up `app.env` somewhere safe, separately from database backups.** The `MASTER_KEY` in it encrypts the provider
   API keys. Losing it loses no videos, but every API key must be entered again (ADR-0005).

6. **Connect Claude (ADR-0007).** The image ships the Claude Code CLI (`/usr/local/bin/claude`, pinned in the
   `Dockerfile` with its SHA-256), but never a login: do not run `claude login` on the VPS or in a container. Instead,
   on a laptop with a browser and Claude Code installed, run `claude setup-token`, sign in with the Claude Pro/Max
   account, and paste the printed token (valid for one year) into the studio's **Pengaturan → Claude**. The studio
   tests it with a minimal call, stores it encrypted under `MASTER_KEY`, and hands it to each CLI call as
   `CLAUDE_CODE_OAUTH_TOKEN`. To bill per token instead, choose **API key** there and fill in the Anthropic row in
   **Pengaturan → API Keys**. Renew the token before it expires; an expired one fails Productions with "Claude rejected
   the subscription token".

When `deploy/docker-compose.yml` or `deploy/Caddyfile` change in a release, copy them to the VPS again before approving
that deploy. The deploy job does not overwrite them, so local edits on the VPS survive.

### 4. GHCR access from the VPS

The image is pushed by the workflow with its own token; the VPS needs read access to pull it. A package pushed from a
private repository starts out private. Either:

- **Keep it private** (recommended while the repository is private): create a *classic* personal access token with only
  `read:packages` (GHCR doesn't accept fine-grained tokens for `docker login`), then as the deploy user on the VPS:
  `echo <token> | docker login ghcr.io -u <github-user> --password-stdin`. Renew it before it expires.
- **Or make it public:** github.com/users/underdos/packages/container/ai-video-generator/settings → Change visibility.
  The image contains no secrets.

The image carries the label `org.opencontainers.image.source`, so after the first push the package is linked to this
repository and the workflow can keep pushing to it.

### Attestations

Every image has BuildKit's SLSA provenance and the release has its CycloneDX SBOMs. GitHub's *signed* attestations
(provenance and SBOM, verifiable with `gh attestation verify oci://ghcr.io/underdos/ai-video-generator:X.Y.Z --repo
underdos/ai-video-generator`) are only available for public repositories, or private ones on GitHub Enterprise Cloud.
The workflow adds them automatically when the repository is public. On Enterprise Cloud, set the repository variable
`SIGNED_ATTESTATIONS` to `true` (Settings → Secrets and variables → Actions → Variables).

Inspect the BuildKit provenance with
`docker buildx imagetools inspect ghcr.io/underdos/ai-video-generator:X.Y.Z --format '{{ json .Provenance }}'`.

## Checklist

- [ ] "Allow GitHub Actions to create and approve pull requests" is on
- [ ] (optional) `RELEASE_PLEASE_TOKEN` repository secret
- [ ] `production` environment: required reviewer, `main` only, secrets `SSH_HOST`, `SSH_USER`, `SSH_PRIVATE_KEY`,
      `SSH_KNOWN_HOSTS` (and `SSH_PORT` if not 22)
- [ ] VPS: Docker + compose plugin, `deploy` user in the `docker` group with the deploy key, ports 80/443, DNS
- [ ] `/opt/ai-video-generator`: `docker-compose.yml`, `Caddyfile`, `.env` (DOMAIN), `app.env` (DATABASE_URL,
      MASTER_KEY), `db.env` (POSTGRES_PASSWORD)
- [ ] `app.env` backed up off the VPS
- [ ] Claude: a `claude setup-token` token pasted in **Pengaturan → Claude** (or the API key backend chosen)
- [ ] GHCR: `docker login ghcr.io` on the VPS with a `read:packages` token, or the package made public
- [ ] (Enterprise Cloud only) `SIGNED_ATTESTATIONS=true` repository variable
