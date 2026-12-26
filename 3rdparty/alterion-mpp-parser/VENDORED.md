# Vendored alterion-mpp-parser 0.2.0

- Upstream: https://github.com/Alterion-Software/Alterion-mpp-parser
- Pinned commit: `bbcd93fab4ab9ac959884cd39735ecfdb1fa7914`
- License: Apache-2.0 (see `LICENSE`)
- Why vendored: crates.io publishes only 0.1.1 (read-only); commit
  `bbcd93f` is 0.2.0 with the MPP14 writer used by the #4266 licensed local
  writer evaluation.

## Local changes (Apache-2.0 section 4(b) notice)

- Corrected the Microsoft Project timestamp epoch: day 0 is 1983-12-31 (so
  day 1 is 1984-01-01), not 1984-01-01. This was proven by the independent
  Microsoft Project 16.0 desktop fixture `mpp14-desktop-delivery.mpp`, whose
  XML reference dates were one day earlier than the vendored reader's output
  (and matches OfficeIMO's `DateTime(1983, 12, 31).AddDays(value >> 16)`).
  The writer uses the same corrected day numbering; the synthetic fixture
  `mpp14-nested.mpp` was adjusted to preserve its intended dates and its
  manifest SHA-256 was updated.
- Restored the resource-name fallback key `739` alongside key `1` in
  `read_resources`, so the synthetic MPP14 fixture (`mpp14-nested.mpp`) still
  reads its two named resources instead of dropping them. Microsoft Project
  16.0 files use key `1`; older/synthetic layouts use key `739`.
- Strip NUL bytes when decoding RTF task notes: Microsoft Project 16.0
  pads the RTF stream with a trailing NUL terminator, and PostgreSQL JSONB
  rejects U+0000 (`unsupported Unicode escape sequence`) when the imported
  snapshot is stored. The import mapper also removes any remaining NUL from
  task notes as defense in depth.
- Write the minimal `/   214` presentation storage that MPXJ 14.x and
  ProjectLibre 1.9.8 require (`Props`, empty `CV_iew`, `CFilter`, `CTable`,
  `CGrouping`, `CEdl`, `CMap`, `CVba` and `CDrawing` storages), plus zeroed
  custom-field table `Props` (`0x044001`). Missing `/   214` made ProjectLibre
  and MPXJ reject the generated file before reading any task.
- Match the MPP14 calendar day block layout read by MPXJ/ProjectLibre: kind at
  offset 0, shift count at 2, u16 start times at 8 with a two-byte stride, and
  u16 shift lengths at 20 with a four-byte stride. The previous u32 layout
  produced zero-length work ranges and `WorkRangeException` in ProjectLibre.
- Write an RTF notes value for every assignment row so its `VarMeta` entry
  exists for independent readers instead of dropping the booking record.
