#!/usr/bin/env bash
set -euo pipefail
repo='yosefdav1303/vestra-pm'
tag='v0.11.0'
target='33c0ca9cc789cd76a86cb40b7b289aa57b468667'
candidate='1045fef2a62bb627c3d7294e14ec21a5fe99cea5'
tree='5af7859be45b8ef0f5fe8af9f0e6a501b711e17a'
run='52455784295'
artifact_id='18118257073'
asset_name='Vestra_0.11.0_x64-setup.exe'
asset_sha='517954aaf4ad74940ddcd898f1947fd0e2408d6e21687df1ce1ef509e35a6efb'
notes_sha='352d35bf1038e0273879103259be62a506956ad0f2d1422fbef694155e168710'
prefix="repos/$repo"
fail() { echo "STOP: $*" >&2; exit 1; }
test "$(gh api "$prefix/git/ref/heads/feat/react-migration" --jq .object.sha)" = "$target" || fail "main advanced"
test "$(gh api "$prefix/git/commits/$target" --jq .tree.sha)" = "$tree" || fail "wrong release tree"
test "$(gh api "$prefix/git/commits/$candidate" --jq .tree.sha)" = "$tree" || fail "candidate not identical"
existing="$(gh api --paginate "$prefix/releases?per_page=100" --jq '.[] | select(.tag_name == "v0.11.0") | .id')"
test -z "$existing" || fail "release or draft already exists"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
if gh api "$prefix/git/ref/tags/$tag" >"$tmp/tag.json" 2>"$tmp/tag.err"; then
  fail "tag already exists"
else
  grep -q 'HTTP 404' "$tmp/tag.err" || fail "tag lookup failed unexpectedly"
fi
echo "PREFLIGHT_PASS main=$target and no existing tag/release"
gh run view "$run" --repo "$repo" --json headSha,conclusion,status >"$tmp/run.json"
jq -e --arg sha "$candidate" '.headSha==$sha and .conclusion=="success" and .status=="completed"' "$tmp/run.json" >/dev/null
gh api "$prefix/actions/runs/$run/artifacts" >"$tmp/artifacts.json"
jq -e --argjson id "$artifact_id" '[.artifacts[] | select(.id==$id and .name=="vestra-rune-windows-x64" and .expired==false)] | length==1' "$tmp/artifacts.json" >/dev/null
gh run download "$run" --repo "$repo" --name vestra-rune-windows-x64 --dir "$tmp/installer"
mapfile -t files < <(find "$tmp/installer" -type f -iname '*.exe')
test "${#files[@]}" -eq 1 || fail "expected one installer"
file="${files[0]}"
test "$(basename "$file")" = "$asset_name" || fail "wrong installer filename"
echo "$asset_sha  $file" | sha256sum --check -
size="$(stat -c %s "$file")"
gh api "$prefix/contents/release/notes.md?ref=$target" --jq .content | base64 -d >"$tmp/notes.md"
echo "$notes_sha  $tmp/notes.md" | sha256sum --check -
echo "ARTIFACT_PASS id=$artifact_id sha256=$asset_sha size=$size notes from $target"
# Create only a new draft. No existing draft/release is touched.
gh release create "$tag" --repo "$repo" --target "$target" --title "Vestra 0.11.0" --notes-file "$tmp/notes.md" --draft --latest=false
release_id="$(gh api --paginate "$prefix/releases?per_page=100" --jq '.[] | select(.tag_name == "v0.11.0") | .id')"
[[ "$release_id" =~ ^[0-9]+$ ]] || fail "expected exactly one new draft release"
gh api "$prefix/releases/$release_id" >"$tmp/draft.json"
jq -e --arg sha "$target" --arg tag "$tag" '.draft==true and .prerelease==false and .tag_name==$tag and .target_commitish==$sha and (.assets|length)==0' "$tmp/draft.json" >/dev/null
jq -e --rawfile notes "$tmp/notes.md" '(.body==$notes) or (.body==($notes|rtrimstr("\n")))' "$tmp/draft.json" >/dev/null || fail "draft notes differ from approved main"
echo "DRAFT_PASS id=$release_id target=$target"
gh release upload "$tag" "$file" --repo "$repo"
# Verify the actual stored GitHub asset digest before publication. A missing or mismatched
# digest stops this workflow, leaving the newly created release draft unpublished.
verified=0
for i in {1..30}; do
  gh api "$prefix/releases/$release_id" >"$tmp/uploaded.json"
  jq -e '.draft==true and (.assets|length)<=1' "$tmp/uploaded.json" >/dev/null || fail "draft changed or unexpected assets"
  if jq -e --arg name "$asset_name" --arg digest "sha256:$asset_sha" --argjson size "$size" '.draft==true and (.assets|length)==1 and .assets[0].name==$name and .assets[0].state=="uploaded" and .assets[0].size==$size and .assets[0].digest==$digest' "$tmp/uploaded.json" >/dev/null; then
    verified=1; break
  fi
  digest="$(jq -r '.assets[0].digest // empty' "$tmp/uploaded.json")"
  test -z "$digest" || test "$digest" = "sha256:$asset_sha" || fail "uploaded digest mismatch"
  sleep 2
done
test "$verified" -eq 1 || fail "asset digest was not verified; draft remains unpublished"
jq -c '{draft,tag_name,target_commitish,asset:(.assets[0]|{id,name,size,digest,state})}' "$tmp/uploaded.json"
echo "ASSET_DIGEST_PASS id=$release_id sha256=$asset_sha"
test "$(gh api "$prefix/git/ref/heads/feat/react-migration" --jq .object.sha)" = "$target" || fail "main changed before publish"
# Validate the tag if GitHub made it at draft creation. Otherwise create the exact lightweight
# tag only now, after the uploaded draft installer was verified. No tag or release is moved.
if ! gh api "$prefix/git/ref/tags/$tag" >"$tmp/tag.json" 2>"$tmp/tag.err"; then
  grep -q 'HTTP 404' "$tmp/tag.err" || fail "tag lookup failed before publish"
  gh api --method POST "$prefix/git/refs" -f ref="refs/tags/$tag" -f sha="$target" >"$tmp/tag.json"
fi
resolve_tag() {
  local sha type
  sha="$(jq -r .object.sha "$tmp/tag.json")"
  type="$(jq -r .object.type "$tmp/tag.json")"
  for i in {1..4}; do
    if test "$type" = commit; then echo "$sha"; return; fi
    test "$type" = tag || fail "unexpected tag object type"
    gh api "$prefix/git/tags/$sha" >"$tmp/tag-object.json"
    sha="$(jq -r .object.sha "$tmp/tag-object.json")"
    type="$(jq -r .object.type "$tmp/tag-object.json")"
  done
  fail "tag resolution too deep"
}
test "$(resolve_tag)" = "$target" || fail "tag points to wrong commit"
echo "TAG_PASS $tag => $target"
# This is the only publication operation. It is gated by all of the preceding checks.
gh api --method PATCH "$prefix/releases/$release_id" -F draft=false -F prerelease=false -f make_latest=true >"$tmp/published.json"
gh api "$prefix/releases/tags/$tag" >"$tmp/final.json"
jq -e --arg tag "$tag" --arg name "$asset_name" --arg digest "sha256:$asset_sha" --argjson id "$release_id" --argjson size "$size" '.id==$id and .tag_name==$tag and .draft==false and .prerelease==false and (.assets|length)==1 and .assets[0].name==$name and .assets[0].state=="uploaded" and .assets[0].size==$size and .assets[0].digest==$digest' "$tmp/final.json" >/dev/null
latest=""
for i in {1..10}; do
  latest="$(gh api "$prefix/releases/latest" --jq .id)"
  test "$latest" = "$release_id" && break
  sleep 2
done
test "$latest" = "$release_id" || fail "published but not Latest"
gh api "$prefix/git/ref/tags/$tag" >"$tmp/tag.json"
test "$(resolve_tag)" = "$target" || fail "published tag does not point to approved commit"
jq -c '{id,tag_name,draft,prerelease,html_url,asset:(.assets[0]|{id,name,size,digest,browser_download_url})}' "$tmp/final.json"
echo "PUBLISH_PASS $tag Latest release=$release_id commit=$target installer_sha256=$asset_sha"
