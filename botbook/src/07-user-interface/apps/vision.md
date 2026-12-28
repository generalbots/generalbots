# Vision

The Vision app accepts image evidence and presents localized findings, OCR and
layout results with explicit unsupported and failure states. Confidence values
are normalized for display only when they are finite and within the supported
range; out-of-range values are omitted from the evidence percentage.

Malformed findings fall back to valid `results` or `detections` returned by the
same analysis record. Review history remains scoped to the active workspace,
and saving reviewed evidence to Drive uses the normal Drive permission and
error states.
