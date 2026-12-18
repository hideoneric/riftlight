#!/usr/bin/env bash
# Prints how long recent successful GitHub Actions runs took, so a change
# to a workflow can be compared with the runs before it. Needs `gh`, signed
# in to an account that can read the repository's Actions.
#
#   scripts/ci-timings.sh [-w workflow] [-n runs] [-b branch] [-e event] [-s date]
#
#   -w  workflow file, default ci.yml
#   -n  number of runs, default 10
#   -b  only runs of this branch
#   -e  only runs from this event (push, pull_request, workflow_dispatch)
#   -s  only runs created on or after this date (2026-12-17)
#
# Times come from each job's own start and end, so time spent waiting for
# a runner is left out. Wall time is from the first job's start to the
# last job's end. Billed minutes round each job up to a whole minute and
# weigh Windows 2x and macOS 10x, which is what a private repository pays
# from its monthly quota (public repositories pay nothing).
#
# Runner speed varies by about 50% from run to run, so compare medians of
# at least five runs with the same cache state: runs that restored a cache
# against runs that restored a cache.
set -euo pipefail

workflow=ci.yml count=10 branch= event= since=
while getopts "w:n:b:e:s:" opt; do
  case $opt in
    w) workflow=$OPTARG ;;
    n) count=$OPTARG ;;
    b) branch=$OPTARG ;;
    e) event=$OPTARG ;;
    s) since=$OPTARG ;;
    *) sed -n '2,13p' "$0"; exit 2 ;;
  esac
done

args=(--workflow "$workflow" --status success --limit "$count" --json databaseId)
[ -n "$branch" ] && args+=(--branch "$branch")
[ -n "$event" ] && args+=(--event "$event")
[ -n "$since" ] && args+=(--created ">=$since")
ids=$(gh run list "${args[@]}" --jq '.[].databaseId')
if [ -z "$ids" ]; then
  echo "No successful runs of $workflow match." >&2
  exit 1
fi

# One line per job, "name<TAB>seconds<TAB>billed minutes", then one
# "~wall time" and one "~billed minutes" line per run. Skipped jobs
# (no start time or no steps) are left out.
rows=$(for id in $ids; do
  gh api "repos/{owner}/{repo}/actions/runs/$id/jobs?per_page=100" --jq '
    [.jobs[] | select(.conclusion == "success" and .started_at and .completed_at)
      | {name, start: (.started_at | fromdate), end: (.completed_at | fromdate),
         weight: (if (.labels | join(" ") | test("macos"; "i")) then 10
                  elif (.labels | join(" ") | test("windows"; "i")) then 2
                  else 1 end)}
      | . + {secs: (.end - .start)}
      | . + {billed: (((.secs + 59) / 60 | floor) * .weight)}]
    | if length == 0 then empty else
        (.[] | "\(.name)\t\(.secs)\t\(.billed)"),
        "~wall time\t\((map(.end) | max) - (map(.start) | min))\t0",
        "~billed minutes\t\(map(.billed) | add)\t0"
      end'
done)

runs=$(wc -w <<<"$ids")
echo "$workflow: $runs successful runs"
echo
sort -t $'\t' -k1,1 -k2,2n <<<"$rows" | awk -F '\t' '
  function flush() {
    if (name == "") return
    median = (n % 2) ? v[(n + 1) / 2] : (v[n / 2] + v[n / 2 + 1]) / 2
    label = substr(name, 1, 1) == "~" ? substr(name, 2) : name
    unit = label == "billed minutes" ? "" : "s"
    printf "%-34s %8s %8s %8s %5d\n", label, median unit, v[1] unit, v[n] unit, n
  }
  BEGIN { printf "%-34s %8s %8s %8s %5s\n", "job", "median", "min", "max", "runs" }
  $1 != name { flush(); name = $1; n = 0 }
  { v[++n] = $2 }
  END { flush() }'
