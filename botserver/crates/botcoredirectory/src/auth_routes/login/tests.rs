    use super::*;

    #[test]
    fn a_wrong_password_without_a_directory_is_401_on_the_desktop() {
        let (status, Json(body)) = without_directory_refusal(true);
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        assert_eq!(body.error, "Invalid email or password");
        let (status, _) = without_directory_refusal(false);
        assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    }
