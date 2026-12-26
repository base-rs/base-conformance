// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

/// One file of a vendored corpus, as the case list that `bake-conformance`'s `conformance:corpus:update` generates gives it to the suite's function that makes it a case.
///
/// The generated list compiles each file into the suite with `include_str!`, so an implementation's tests never read a path in another crate. Its entry for the file is `identifier => $crate::case_function($crate::list_module::FILES[index])`, where the case function is the one the suite names in its corpus declaration:
///
/// ```
/// use base_conformance::{Case, CorpusFile, NoFeature, Origin};
/// # #[derive(Debug)]
/// # enum Hpack {}
/// # impl base_conformance::Protocol for Hpack {
/// #     const NAME: &'static str = "hpack";
/// #     const TIMEOUT: std::time::Duration = std::time::Duration::from_secs(1);
/// #     type Feature = NoFeature;
/// #     type Handshake = ();
/// #     type Frame = ();
/// #     type Observation = ();
/// #     type Report = ();
/// #     type Pattern = Pattern;
/// #     fn handshake(_: &(), _: base_conformance::Role, _: &[NoFeature]) -> Vec<base_conformance::Step<Self>> { Vec::new() }
/// # }
/// # #[derive(Debug)]
/// # struct Pattern;
/// # impl std::fmt::Display for Pattern { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.write_str("") } }
/// # impl base_conformance::Pattern<Hpack> for Pattern {
/// #     type State = ();
/// #     fn observe(&self, _: &mut (), _: &base_conformance::Event<Hpack>, _: &base_conformance::Captures) -> base_conformance::Progress { base_conformance::Progress::Pending }
/// # }
///
/// /// A story of hpack-test-case, decoded in one compression context.
/// pub fn story(file: CorpusFile) -> Case<Hpack> {
///     let story = file.path.strip_suffix(".json").unwrap_or(file.path);
///     Case::server(file.identifier).origin(Origin::upstream("hpack-test-case", story))
///     // The steps, read from `file.contents`.
/// }
///
/// let file = CorpusFile { identifier: "nghttp2_story_00", path: "nghttp2/story_00.json", contents: "{}" };
/// assert_eq!(story(file).identifier(), "nghttp2_story_00");
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CorpusFile {
    /// The case's identifier, from the file's path, such as `nghttp2_story_00`: unique among the suite's cases of its role, and the name of its generated test.
    pub identifier: &'static str,
    /// The file's path in the corpus, such as `nghttp2/story_00.json`, from which the case's origin names it.
    pub path: &'static str,
    /// The file's contents.
    pub contents: &'static str,
}
