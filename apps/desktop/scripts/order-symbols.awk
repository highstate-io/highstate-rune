function plain(name) {
  if (macho) sub(/^_/, "", name)
  sub(/\.llvm\.[0-9]+$/, "", name)
  gsub(/Cs[0-9A-Za-z][0-9A-Za-z]?[0-9A-Za-z]?[0-9A-Za-z]?[0-9A-Za-z]?[0-9A-Za-z]?[0-9A-Za-z]?[0-9A-Za-z]?[0-9A-Za-z]?[0-9A-Za-z]?[0-9A-Za-z]?[0-9A-Za-z]?_/, "C", name)
  gsub(/B[0-9A-Za-z]?[0-9A-Za-z]?[0-9A-Za-z]?_/, "B_", name)
  return name
}
BEGIN {
  while ((getline line < list) > 0) {
    if (line != "" && line !~ /^#/ && !(line in rank)) rank[line] = ++count
  }
  if (baseline != "") {
    while ((getline line < baseline) > 0) {
      if (line != "" && line !~ /^#/ && !(line in old)) { old[line] = 1; old_count++ }
    }
  }
}

# Darwin prefixes C and Rust symbols with an underscore. On Linux nm also prints
# headings for archive members, which do not name a symbol.
(macho && /^_/) || (!macho && NF == 1 && $0 !~ /[: \t]/) {
  key = plain($0)
  if (key in old) delete old[key]
  if (!(key in rank) || $0 in seen) next
  seen[$0] = 1
  if (key ~ /highstate_/) highstate[key] = 1
  print rank[key] "\t" $0
}

END {
  if (baseline != "") {
    for (key in old) missing++
    for (key in highstate) matched++
    printf "link order: base %d/%d, current highstate_* matches %d (same objects)\n", old_count - missing, old_count, matched > report
  }
}
