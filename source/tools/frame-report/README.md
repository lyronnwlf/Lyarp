# Compare frame timing windows

Run with Python 3.9 or newer. Give the log, a start (inclusive), an end
(exclusive) and a new output stem. Use the same scene and settings for each run.

    python frame_report.py run.log 2026-01-01T09:00:00-03:00 2026-01-01T12:02:00Z sample
    python -m unittest

This example selects two minutes starting at noon UTC. Both boundaries and
the presentation summary timestamps must include `Z` or a numeric offset
such as `+05:30`. Fractions of a second may contain up to six digits. The
tool compares instants in UTC and writes UTC timestamps ending in `Z`.
It rejects missing offsets, invalid timestamps and empty or reversed intervals.

The CSV keeps individual reports, selected by the timestamp of the presentation
summary. The JSON gives FPS from frame-weighted milliseconds, the median of
window P95 values and the largest reported interval. A full-run P95 cannot be
reconstructed from window percentiles. Boundaries select whole reports.

Optional GPU columns need LARP_CARD_TIMES=1 and a matching frame count.
The logger lists only the heaviest zones. A missing zone stays unknown and
coverage counts reports containing each metric. Queue waits may overlap.

## RX 7600: pipeline and streaming A/B

Use the same build, save, route, graphics settings, and frame-generation mode
for both trials. Start from equivalent warmed caches that include a populated
`drawn-pipelines.txt`. Repeat in reverse order to check for run-order effects.

1. **Pipeline trial:** hold `--stream-budget` fixed. Compare
   `LARP_PIPELINE_PREWARM` unset against `LARP_PIPELINE_PREWARM=used`.
   Leave `LARP_KEEP_DRAWN_PIPELINES` at its default for both. `used` selects
   previously drawn graphics recipes and all compute recipes for the recorded
   startup queue; it falls back to all recipes without a drawn list. Check the
   startup log for `omitted_undrawn_graphics`. Compare time to playable as well
   as frame times along the route.
2. **Streaming trial:** hold pipeline settings fixed. Run with explicit
   `--stream-budget 3000` and `--stream-budget 3500`, respectively. Record
   where and when flicker or missing textures occur. Compare frame tails,
   pager reports and local/shared GPU memory before choosing a default.

The JSON includes median window P99, sampled local/shared GPU-memory peaks,
and timestamped pager reports. Pager reports retain their original interval:
do not add a “since the start” count to interval counts or assume that a
report inside the selection counts only events inside it. An empty report
list is not proof of zero refusals. Use a per-present capture for whole-route
P95/P99 and time lost to hitches; those cannot be recovered from log summaries.
