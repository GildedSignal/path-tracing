#!/usr/bin/env bash
# Nature: run scenarios on the real server, print the trace.
# usage: oracles/nature/run.sh <scenario.txt>... > trace.txt
#
# NATURE_VERSION picks the game: 26.2 (the default) or 26.3. The version fixes the server jar and its
# libraries; NATURE_JAR and NATURE_LIBS override either.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
jdk="${NATURE_JDK:-D:/path-tracing-deps/data/java/java-runtime-epsilon/bin}"
version="${NATURE_VERSION:-26.2}"
case "$version" in
  26.2) jar="${NATURE_JAR:-D:/path-tracing-lab/server/versions/26.2/server-26.2.jar}"
        libs="${NATURE_LIBS:-D:/path-tracing-lab/server/libraries}" ;;
  26.3) jar="${NATURE_JAR:-D:/path-tracing-deps/minecraft-26.3-server.jar}"
        libs="${NATURE_LIBS:-}" ;; # a bundle's libraries are its own
  *) echo "run.sh: NATURE_VERSION is 26.2 or 26.3, not $version" >&2; exit 2 ;;
esac
work="${NATURE_WORK:-D:/path-tracing-target/nature}"
classes="$work/classes-$(basename "$jar" .jar)" # the harness is compiled against one jar; keep them apart
mkdir -p "$classes"
# The jar is signed, so no class may join its packages; nature runs from an unsigned extraction of it
# (on D:, never in git), which RandomSupport.java can shadow.
unsigned="${NATURE_UNSIGNED_ROOT:-D:/path-tracing-target/nature-unsigned}/$(basename "$jar" .jar)" # shared by every run: extracted once
ownlibs="$unsigned-libraries"
# 26.3 ships as a bundle: the server is the jar inside META-INF/versions/, its libraries sit under
# META-INF/libraries/. Both are unpacked beside 26.2's extraction and used the same way.
[ -n "$libs" ] || libs="$ownlibs"
extracted=1
[ -f "$unsigned/version.json" ] || extracted=0
[ "$libs" != "$ownlibs" ] || [ -n "$(find "$ownlibs" -name '*.jar' -print -quit 2>/dev/null)" ] || extracted=0
if [ $extracted = 0 ]; then
  rm -rf "$unsigned"; mkdir -p "$unsigned"
  server="$jar"
  inner=$("$jdk/jar" tf "$jar" | grep -E '^META-INF/versions/[^/]+/[^/]+\.jar$' | head -1 || true)
  if [ -n "$inner" ]; then
    unpack="$unsigned-unpack"; rm -rf "$unpack"; mkdir -p "$unpack"
    (cd "$unpack" && "$jdk/jar" xf "$jar" "$inner")
    server="$unpack/$inner"
  fi
  (cd "$unsigned" && "$jdk/jar" xf "$server")
  rm -f "$unsigned"/META-INF/*.SF "$unsigned"/META-INF/*.RSA "$unsigned"/META-INF/*.DSA
  if [ "$libs" = "$ownlibs" ]; then
    rm -rf "$ownlibs"; mkdir -p "$ownlibs"
    (cd "$ownlibs" && "$jdk/jar" xf "$jar" META-INF/libraries)
    mv "$ownlibs/META-INF/libraries/"* "$ownlibs/"; rm -rf "$ownlibs/META-INF"
  fi
  [ -z "${unpack:-}" ] || rm -rf "$unpack"
fi
cp="$unsigned$(find "$libs" -name '*.jar' | sort | sed 's/^/;/' | tr -d '\n')"
if [ ! -f "$classes/Nature.class" ] || [ "$here/Nature.java" -nt "$classes/Nature.class" ] || [ "$here/RandomSupport.java" -nt "$classes/Nature.class" ] || [ "$here/RandomOracle.java" -nt "$classes/Nature.class" ]; then
  # RandomSupport.java shadows the jar's class (it comes first on the classpath): seeds from a counter, not the clock
  "$jdk/javac" -nowarn -cp "$cp" -d "$classes" "$here/RandomSupport.java" "$here/Nature.java" "$here/RandomOracle.java" >&2
fi
rm -rf "$work/world"
# The world is the scenario's ground. 26.3's harness asks for the flat_all_dimensions preset (bedrock
# and sandstone, top y=3, inside every scenario's box); 26.2's asks for flat (bedrock, dirt, grass, top
# y=-61, under it). The corpus is built for 26.2's ground, so 26.3 plays in the same one: a data pack in
# the world (the level Nature.java names) gives the preset 26.3 asks for the settings both jars carry
# for flat. The rules stay 26.3's; only the ground is 26.2's.
if [ "$version" = 26.3 ]; then
  pack="$work/world/nature/datapacks/nature-ground"
  mkdir -p "$pack/data/minecraft/worldgen/world_preset"
  cp "$unsigned/data/minecraft/worldgen/world_preset/flat.json" "$pack/data/minecraft/worldgen/world_preset/flat_all_dimensions.json"
  # the pack's format is the jar's own data pack version; 26.x wants it as a range
  format=$(grep -o '"data_major"[^,}]*' "$unsigned/version.json" | grep -o '[0-9][0-9]*')
  [ -n "$format" ] || { echo "run.sh: no data pack version in $unsigned/version.json" >&2; exit 2; }
  printf '{"pack":{"description":"nature: the 26.2 ground","min_format":%s,"max_format":%s}}\n' "$format" "$format" > "$pack/pack.mcmeta"
fi
# a heap cap: twelve lanes of uncapped servers (8 GB each by default) froze the machine
"$jdk/java" -Xss4m ${NATURE_JAVA_OPTS:--Xmx2g} -cp "$classes;$cp" "${NATURE_MAIN:-Nature}" "$work/world" "$@" 2> "$work/server.log"
