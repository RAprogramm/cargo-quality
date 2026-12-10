// SPDX-FileCopyrightText: 2026 RAprogramm <andrey.rozanov.vl@gmail.com>
// SPDX-License-Identifier: MIT

#[allow(unused_imports)]
use super::*;

/// A qualified path eligible for rewriting to a bare imported name.
pub(crate) struct Candidate {
    /// Full colon-joined path
    pub(crate) path:  String,
    /// Final segment the rewrite leaves behind
    pub(crate) ident: String,
    /// Byte range of the leading segments to delete
    pub(crate) range: Range<usize>
}
