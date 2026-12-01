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
cp="$jar$(find "$libs" -name '*.jar' | sort | sed 's/^/;/' | tr -d '\n')"
if [ ! -f "$work/classes/Nature.class" ] || [ "$here/Nature.java" -nt "$work/classes/Nature.class" ]; then
  "$jdk/javac" -nowarn -cp "$cp" -d "$work/classes" "$here/Nature.java" >&2
fi
rm -rf "$work/world"
"$jdk/java" -Xss4m -cp "$work/classes;$cp" Nature "$work/world" "$@" 2> "$work/server.log"
