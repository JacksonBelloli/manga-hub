use app::models::User;
use laravel::model::create;
use laravel::testing::prelude::*;

fn app_with_registration_disabled() -> Application {
    app::testing::configure()
        .with_env("MANGAHUB_ALLOW_REGISTRATION", "false")
        .create()
}

#[laravel::test]
async fn users_can_register_when_registration_is_enabled(
    app: Application,
) -> laravel::Result<()> {
    app.get("/register")
        .await
        .assert_ok()
        .assert_inertia()
        .component("Auth/Register")
        .equals("allowRegistration", true)
        .equals("auth", serde_json::Value::Null);

    let response = app
        .post("/register")
        .form([
            ("name", "Jackson"),
            ("email", "Jackson@Example.com"),
            ("password", "super-secret-pass"),
        ])
        .await;

    response.assert_redirect_to("/").assert_authenticated();

    let created = User::first_where(User::email.eq("jackson@example.com"))
        .await?
        .expect("registered user should exist with lowercase email");
    assert_eq!(created.name, "Jackson");

    app.get("/")
        .with_cookies_from(&response)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("auth.email", "jackson@example.com")
        .missing("auth.password")
        .missing("auth.remember_token");

    Ok(())
}

#[laravel::test(app = app_with_registration_disabled)]
async fn registration_routes_are_forbidden_when_disabled_but_login_still_works(
    app: Application,
) -> laravel::Result<()> {
    app.get("/login")
        .await
        .assert_ok()
        .assert_inertia()
        .component("Auth/Login")
        .equals("allowRegistration", false);

    app.get("/register").await.assert_forbidden();

    app.post("/register")
        .form([
            ("name", "Blocked"),
            ("email", "blocked@example.com"),
            ("password", "super-secret-pass"),
        ])
        .await
        .assert_forbidden();

    let user = create!(User::factory() {
        email: "owner@example.com",
        password: "secret-password",
    })
    .await?;

    let login = app
        .post("/login")
        .form([("email", "owner@example.com"), ("password", "secret-password")])
        .await;

    login.assert_redirect_to("/").assert_authenticated_as(&user);

    app.post("/logout")
        .with_cookies_from(&login)
        .await
        .assert_redirect_to("/login")
        .assert_guest();

    Ok(())
}

#[laravel::test]
async fn login_rejects_invalid_credentials_and_throttles_excessive_attempts(
    app: Application,
) -> laravel::Result<()> {
    let user = create!(User::factory() {
        email: "reader@example.com",
        password: "correct-password",
    })
    .await?;

    for _ in 0..5 {
        app.post("/login")
            .with_ip([198, 51, 100, 10])
            .form([
                ("email", user.email.as_str()),
                ("password", "wrong-password"),
            ])
            .await
            .assert_redirect()
            .assert_guest();
    }

    app.post("/login")
        .with_ip([198, 51, 100, 10])
        .form([
            ("email", user.email.as_str()),
            ("password", "correct-password"),
        ])
        .await
        .assert_too_many_requests();

    Ok(())
}

#[laravel::test]
async fn authenticated_users_are_redirected_away_from_guest_auth_pages(
    app: Application,
) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.get("/login")
        .acting_as(&user)
        .await
        .assert_redirect_to("/");

    app.get("/register")
        .acting_as(&user)
        .await
        .assert_redirect_to("/");

    Ok(())
}
