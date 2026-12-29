#!/bin/bash
# Prints the way up from this process, and what macOS says about each step.
out="$1"
{
echo "== $2 TERM_PROGRAM=$TERM_PROGRAM CF=$__CFBundleIdentifier"
p=$$
while [ "$p" -gt 0 ] 2>/dev/null; do
  ps -o pid=,ppid=,uid=,tty=,ucomm=,comm= -p "$p"
  lsappinfo info -only bundleid,name,applicationtype,bundlepath "#$p" 2>&1 | tr '\n' ' ' | cut -c1-400; echo
  [ "$p" = 1 ] && break
  p=$(ps -o ppid= -p "$p" | tr -d ' ')
done
echo "== end"
} >"$out.new" 2>&1
mv "$out.new" "$out"
