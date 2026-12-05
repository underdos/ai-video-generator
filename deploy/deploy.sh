#!/usr/bin/env bash
# Deploy one release to the VPS, and roll back if it is unhealthy
# (spec #1, US 108–109). See docs/deploy.md.
#
#   deploy.sh <version>        e.g. deploy.sh 1.4.0  (no leading "v")
#
# The release workflow pipes this script over SSH (`ssh vps bash -s -- 1.4.0`),
# so the VPS always runs the version that matches the workflow. It can also be
# run by hand on the VPS.
#
# In DEPLOY_DIR (default /opt/ai-video-generator) it sets APP_TAG=<version> in
# `.env` (other lines are kept), runs `docker compose pull && docker compose
# up -d`, and polls the app's /health from inside the `app` container until it
# reports status ok and this version. If that fails, it puts back the previous
# APP_TAG and deploys that again.
#
# Exit codes: 0 deployed; 1 release failed (rolled back, or nothing to roll back
# to); 2 release failed and the rollback failed too; 64 bad usage.
#
# Environment: DEPLOY_DIR, HEALTH_ATTEMPTS (default 24), HEALTH_INTERVAL
# seconds between attempts (default 5).
set -euo pipefail

version=${1-}
deploy_dir=${DEPLOY_DIR:-/opt/ai-video-generator}
health_attempts=${HEALTH_ATTEMPTS:-24}
health_interval=${HEALTH_INTERVAL:-5}

log() { printf 'deploy: %s\n' "$*" >&2; }

if [[ ! $version =~ ^[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.-]+)?$ ]]; then
  log "usage: deploy.sh <version>  (semver without a leading v, got '${version}')"
  exit 64
fi

cd "$deploy_dir"
if [[ ! -f docker-compose.yml ]]; then
  log "no docker-compose.yml in $deploy_dir (see docs/deploy.md)"
  exit 64
fi
touch .env

# The tag in .env, or nothing on the first deploy.
current_tag() { sed -n 's/^APP_TAG=//p' .env | tail -n 1; }

# Rewrite .env with APP_TAG=<tag>, keeping every other line.
set_tag() {
  local tmp
  tmp=$(mktemp .env.XXXXXX) || return 1
  { grep -v '^APP_TAG=' .env || true; printf 'APP_TAG=%s\n' "$1"; } > "$tmp" \
    && chmod --reference=.env "$tmp" \
    && mv "$tmp" .env
}

roll_out() {
  log "rolling out $1"
  set_tag "$1" && docker compose pull && docker compose up -d
}

healthy() {
  local attempt body
  for ((attempt = 1; attempt <= health_attempts; attempt++)); do
    if body=$(docker compose exec -T app curl -fsS http://127.0.0.1:3000/health 2>/dev/null) \
      && [[ $body == *'"status":"ok"'* && $body == *"\"version\":\"$1\""* ]]; then
      log "$1 is healthy"
      return 0
    fi
    sleep "$health_interval"
  done
  log "$1 did not report healthy after $health_attempts attempts"
  return 1
}

previous=$(current_tag)

if roll_out "$version" && healthy "$version"; then
  log "deployed $version"
  exit 0
fi

log "release $version failed"
if [[ -z $previous || $previous == "$version" ]]; then
  log "no previous release to roll back to"
  exit 1
fi

if roll_out "$previous" && healthy "$previous"; then
  log "rolled back to $previous"
  exit 1
fi

log "rollback to $previous failed: the studio may be down"
exit 2
