# Learn

The Learn app lists courses and lessons, keeps enrollment and progress states
honest, and renders certificates and badges from the active workspace. Course
and lesson identifiers are escaped before entering data attributes or inline
handlers; course cards never interpolate raw API values into executable HTML.
Lesson-outline buttons carry their lesson IDs as escaped data values.

Progress statistics remain unavailable until a valid summary response loads;
actual zero is shown only after that summary loads. A deterministic sample
course fixture provides lessons, progress and certificate fields without paid
model calls or external side effects.
