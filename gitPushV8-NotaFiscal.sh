#!/usr/bin/env bash
# GitHub push sécurisé : Recycling System V8-NotaFiscal UNIQUEMENT
# Usage : bash gitPushV8-NotaFiscal-corrige.sh --check|--apply
set -Eeuo pipefail

PROJECT='/media/user/skllnxs.cloud/Projets/LXO/V8-NotaFiscal/recycling-system-v8-notafiscal/desktop'
EXPECTED_REPO='expatsuccess-agency/recycling-system-desktop-notafiscal'
MODE="${1:---check}"
case "$MODE" in
  --check|--apply) ;;
  -h|--help) printf 'Usage : %s --check|--apply\n' "$0"; exit 0 ;;
  *) echo "Option inconnue : $MODE" >&2; exit 2 ;;
esac
[[ $# -le 1 ]] || { echo 'Une seule option à la fois.' >&2; exit 2; }
[[ ${EUID} -ne 0 ]] || { echo 'ERREUR : ne pas lancer comme root.' >&2; exit 1; }
for cmd in git bash; do command -v "$cmd" >/dev/null || { echo "Outil absent : $cmd" >&2; exit 1; }; done
[[ -d "$PROJECT/.git" || -f "$PROJECT/.git" ]] || { echo "Dépôt Git absent : $PROJECT" >&2; exit 1; }
cd "$PROJECT"
[[ "$(git rev-parse --show-toplevel)" == "$PROJECT" ]] || { echo 'Le chemin attendu n’est pas la racine du dépôt.' >&2; exit 1; }

branch="$(git symbolic-ref --quiet --short HEAD)" || { echo 'HEAD détachée : push annulé.' >&2; exit 1; }
remote="$(git remote get-url --push origin)" || { echo 'Remote origin absent.' >&2; exit 1; }
# Ne faire confiance qu'à l'identité exacte du dépôt et aux formats connus.
case "$remote" in
  "https://github.com/$EXPECTED_REPO"|"https://github.com/$EXPECTED_REPO.git"|\
  "git@github.com:$EXPECTED_REPO"|"git@github.com:$EXPECTED_REPO.git"|\
  "git@github-recycling:$EXPECTED_REPO"|"git@github-recycling:$EXPECTED_REPO.git") ;;
  *) echo "ERREUR : remote origin inattendu : $remote" >&2; exit 1 ;;
esac

# L'alias github-recycling doit effectivement pointer sur github.com.
if [[ "$remote" == git@github-recycling:* ]]; then
  if command -v ssh >/dev/null; then
    alias_host="$(ssh -G github-recycling 2>/dev/null | awk 'tolower($1)=="hostname" { print tolower($2); exit }')"
    [[ "$alias_host" == github.com ]] || {
      echo "ERREUR : l'alias SSH github-recycling pointe sur '$alias_host' et non github.com." >&2
      exit 1
    }
  else
    echo 'ERREUR : ssh introuvable pour vérifier l’alias.' >&2; exit 1
  fi
fi

is_sensitive() {
  local name="$1" base="${1##*/}" 
  case "/$name/" in
    */node_modules/*|*/target/*|*/dist/*|*/build/*|*/.cache/*|*/.venv/*|*/__pycache__/*|*/.ui-patch-backups/*|*/.git/*) return 0 ;;
  esac
  case "$base" in
    .env|.env.*|*.pem|*.pfx|*.p12|*.key|*.lic|*.sqlite|*.sqlite3|*.db|*.db-wal|*.db-shm|*.db-journal|*.log|*.zip|*.7z|*.tar|*.AppImage|*.deb|*.exe|*.msi|*.bak|*.orig|*.rej|*.backup-*|*~|SHA256SUMS|SHA256SUMS.txt) return 0 ;;
  esac
  case "$name" in
    *private*key*|*private_key*|*license_private*|*licence_private*) return 0 ;;
  esac
  return 1
}

# Contrôle à partir de noms délimités NUL (espaces et accents acceptés).
check_paths_from_stdin() {
  local p blocked=0
  while IFS= read -r -d '' p; do
    if is_sensitive "$p"; then
      printf 'BLOQUÉ (fichier sensible ou artefact) : %s\n' "$p" >&2
      blocked=1
    fi
  done
  return "$blocked"
}

printf '\n=== RECYCLING SYSTEM V8-NOTAFISCAL — %s ===\n' "$MODE"
printf 'Dossier : %s\nDépôt : %s\nBranche : %s\n' "$PROJECT" "$remote" "$branch"
printf '\n=== État Git ===\n'
git status --short
printf '\n=== Changements déjà indexés ===\n'
git diff --cached --stat
if ! check_paths_from_stdin < <(git diff --cached --name-only -z); then
  echo 'ERREUR : désindexer les fichiers indiqués avant tout push (git restore --staged -- <chemin>).' >&2
  exit 1
fi

if [[ "$MODE" == '--check' ]]; then
  echo
  echo '=== Fichiers suivis susceptibles de bloquer un futur push s’ils sont modifiés ==='
  while IFS= read -r -d '' p; do
    if is_sensitive "$p"; then printf 'Suivi par Git (non forcément modifié) : %s\n' "$p"; fi
  done < <(git ls-files --cached -z)
  echo
  echo 'Contrôle local terminé. Aucun commit, aucun push, aucun fichier modifié.'
  echo 'Note : --apply vérifie également les commits distants et le contenu indexé.'
  exit 0
fi

printf '\n=== Synchronisation des références GitHub ===\n'
git fetch origin --prune
if git show-ref --verify --quiet "refs/remotes/origin/$branch"; then
  if ! git merge-base --is-ancestor "origin/$branch" HEAD; then
    echo "ERREUR : origin/$branch contient des commits absents localement. Aucun force-push." >&2
    exit 1
  fi
fi

# Ajouter des règles locales une seule fois, sans modifier .gitignore du dépôt.
exclude="$(git rev-parse --git-path info/exclude)"
mkdir -p "$(dirname "$exclude")"
if ! grep -Fqx '# Recycling V8-NotaFiscal - exclusions locales' "$exclude" 2>/dev/null; then
  cat >> "$exclude" <<'EXCLUDE'

# Recycling V8-NotaFiscal - exclusions locales
node_modules/
src-tauri/target/
target/
dist/
build/
.cache/
.venv/
.ui-patch-backups/
__pycache__/
*.backup-*
*.bak
*.log
*.zip
*.AppImage
*.pfx
*.p12
*.pem
*.key
*.lic
*.sqlite
*.sqlite3
*.db
*.db-wal
*.db-shm
.env
.env.*
SHA256SUMS
SHA256SUMS.txt
EXCLUDE
fi

printf '\n=== Préparation des sources ===\n'
git add -A
printf '\n=== Changements à commiter ===\n'
git --no-pager diff --cached --stat
if ! check_paths_from_stdin < <(git diff --cached --name-only -z); then
  echo 'Push interrompu. Les fichiers sensibles sont seulement indexés ; rien n’a été publié.' >&2
  echo 'Utiliser git restore --staged -- <chemin> puis relancer.' >&2
  exit 1
fi

if ! git diff --cached --quiet; then
  echo '=== Contrôle de formatage (avertissements non bloquants) ==='
  git --no-pager diff --cached --check || echo 'ATTENTION : formatage Git à examiner.'
  printf '\nATTENTION : relis les modifications et les suppressions dans le diff.\n'
  read -r -p "Créer le commit sur '$branch' ? (oui/non) : " answer
  [[ "$answer" == oui ]] || { echo 'Annulé ; aucun commit ni push.'; exit 0; }
  git commit -m 'chore(notafiscal): update V8 NotaFiscal desktop sources'
else
  echo 'Aucun nouveau fichier à commiter.'
fi

# Éviter l’envoi de nouveaux commits locaux contenant des artefacts ou secrets.
if git show-ref --verify --quiet "refs/remotes/origin/$branch"; then
  if ! check_paths_from_stdin < <(git diff --name-only -z "origin/$branch..HEAD"); then
    echo 'ERREUR : des commits locaux à publier contiennent des chemins sensibles.' >&2
    exit 1
  fi
else
  echo "ATTENTION : branche origin/$branch inexistante : inspecter les commits avant création distante."
  read -r -p 'Créer cette branche sur GitHub ? (oui/non) : ' answer
  [[ "$answer" == oui ]] || exit 0
fi

printf '\n=== Push GitHub (sans --force) ===\n'
git push -u origin "$branch"
printf '\n=== État final ===\n'
git status -sb
git log -1 --oneline
echo 'SUCCÈS : push V8-NotaFiscal terminé.'

