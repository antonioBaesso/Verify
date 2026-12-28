#!/bin/sh
# Makes the pictures of the README from the window, with a computer that does not exist.
# Needs ImageMagick, besides what the window tests need.
set -eu
cd "$(dirname "$0")/.."

shots=$(mktemp -d)
trap 'rm -rf "$shots"' EXIT
SHOTS=$shots cargo test --quiet --locked -p verify-app --test window shows_the_example_of_the_readme

for lang in en pt; do
    # The report is a window over the page.
    magick "$shots/1-errors-$lang.png" -fill black -colorize 55 \
        \( "$shots/2-report-$lang.png" -background '#171b21' -flatten \) \
        -gravity center -composite "$shots/2-over-$lang.png"
    case $lang in
        en) file=docs/verify.gif ;;
        pt) file=docs/verify.pt-BR.gif ;;
    esac
    magick -loop 0 -delay 350 "$shots/1-errors-$lang.png" "$shots/2-over-$lang.png" \
        "$shots/4-history-$lang.png" "$shots/3-errors-$lang.png" \
        +dither -colors 128 -layers optimize "$file"
    echo "$file"
done
