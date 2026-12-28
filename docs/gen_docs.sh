#!/bin/bash
# Run from the MAA website's docs directory, or pass it as the first argument.
set -eu

source_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
destination=${1:-.}

for lang in en-US zh-CN zh-TW ja-JP ko-KR; do
  lang_lower=$(echo "$lang" | tr '[:upper:]' '[:lower:]')
  output_dir="$destination/$lang_lower/manual/cli"
  order=0

  while read -r filename icon; do
    file="$source_dir/$lang/$filename"

    mkdir -p "$output_dir"
    order=$((order + 1))
    {
      echo "---"
      echo "order: $order"
      echo "icon: $icon"
      echo "---"
      echo
      sed -E \
        -e 's#(\]\(|\]: )\.\./\.\./(examples|schemas)/#\1https://github.com/MaaAssistantArknights/maa-cli/blob/main/\2/#g' \
        -e 's|\]: \.\./\.\./examples$|]: https://github.com/MaaAssistantArknights/maa-cli/tree/main/examples|' \
        -e 's|\]\(\.\./agent\.md\)|](https://github.com/MaaAssistantArknights/maa-cli/blob/main/docs/agent.md)|g' \
        -e 's#\]\([0-9]{2}-#](#g' \
        -e 's|https://maa\.plus/docs/[^/]+/([^ )]+)\.html|../../\1.md|g' "$file"
    } > "$output_dir/$(sed -E 's/^[0-9]{2}-//' <<< "$filename")"
  done <<'PAGES'
README.md material-symbols:menu-book
01-install.md material-symbols:download
02-quickstart.md material-symbols:rocket-launch
03-profile.md material-symbols:settings
04-devices.md material-symbols:devices
05-commands.md material-symbols:summarize
06-tasks.md material-symbols:checklist
07-background.md material-symbols:schedule
08-update.md material-symbols:system-update
09-migration.md material-symbols:upgrade
10-faq.md ph:question-fill
PAGES
done
