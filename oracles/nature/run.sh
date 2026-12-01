#!/usr/bin/env bash
# Nature: run scenarios on the real 26.2 server, print the trace.
# usage: oracles/nature/run.sh <scenario.txt>... > trace.txt
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
jdk="${NATURE_JDK:-D:/path-tracing-deps/data/java/java-runtime-epsilon/bin}"
jar="${NATURE_JAR:-D:/path-tracing-lab/server/versions/26.2/server-26.2.jar}"
libs="${NATURE_LIBS:-D:/path-tracing-lab/server/libraries}"
work="${NATURE_WORK:-D:/path-tracing-target/nature}"
mkdir -p "$work/classes"
# The jar is signed, so no class may join its packages; nature runs from an unsigned extraction of it
# (on D:, never in git), which RandomSupport.java can shadow.
unsigned="${NATURE_UNSIGNED_ROOT:-D:/path-tracing-target/nature-unsigned}/$(basename "$jar" .jar)" # shared by every run: extracted once
if [ ! -f "$unsigned/version.json" ]; then
  rm -rf "$unsigned"; mkdir -p "$unsigned"
  (cd "$unsigned" && "$jdk/jar" xf "$jar" && rm -f META-INF/*.SF META-INF/*.RSA META-INF/*.DSA)
fi
cp="$unsigned$(find "$libs" -name '*.jar' | sort | sed 's/^/;/' | tr -d '\n')"
if [ ! -f "$work/classes/Nature.class" ] || [ "$here/Nature.java" -nt "$work/classes/Nature.class" ] || [ "$here/RandomSupport.java" -nt "$work/classes/Nature.class" ] || [ "$here/RandomOracle.java" -nt "$work/classes/Nature.class" ]; then
  # RandomSupport.java shadows the jar's class (it comes first on the classpath): seeds from a counter, not the clock
  "$jdk/javac" -nowarn -cp "$cp" -d "$work/classes" "$here/RandomSupport.java" "$here/Nature.java" "$here/RandomOracle.java" >&2
fi
rm -rf "$work/world"
"$jdk/java" -Xss4m -cp "$work/classes;$cp" "${NATURE_MAIN:-Nature}" "$work/world" "$@" 2> "$work/server.log"
