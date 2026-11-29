/// A credential (the user's token, the client secret). Threats T10/T16: no
/// `Debug`, `Display`, `Serialize` nor `Clone`, so it cannot reach a log,
/// an error message or a response by accident; [`Secret::expose`] is the
/// only way out, and is called where the credential is sent.
///
/// ```
/// let s = portal_auth::Secret::new("t".to_owned());
/// assert_eq!(s.expose(), "t");
/// fn serializable<T: serde::Serialize>(_: &T) {}
/// serializable(&"the doctests below fail for the trait, not the imports");
/// ```
///
/// ```compile_fail
/// let s = portal_auth::Secret::new("t".to_owned());
/// println!("{s:?}");
/// ```
///
/// ```compile_fail
/// let s = portal_auth::Secret::new("t".to_owned());
/// println!("{s}");
/// ```
///
/// ```compile_fail
/// fn serializable<T: serde::Serialize>(_: &T) {}
/// serializable(&portal_auth::Secret::new("t".to_owned()));
/// ```
///
/// ```compile_fail
/// let s = portal_auth::Secret::new("t".to_owned());
/// let _copy = s.clone();
/// ```
pub struct Secret(String);

impl Secret {
    pub fn new(value: String) -> Self {
        Self(value)
    }

    pub fn expose(&self) -> &str {
        &self.0
    }
}
