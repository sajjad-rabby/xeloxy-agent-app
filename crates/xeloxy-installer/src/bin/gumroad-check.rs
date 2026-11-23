//! Verify a Gumroad licence key with Gumroad's official API.
//!
//! This is a developer and release tool. It is not shipped in the customer
//! setup, because Gumroad already delivers the installer only to purchasers.
//! The product id is a public identifier, not a credential. The licence key
//! is read from standard input so it never appears in a process list, a log
//! or a command line.

use serde::Deserialize;

/// The product this release is sold under.
const PRODUCT_ID: &str = "58qyfyoDxE0RXPGeQQoGaA==";
const VERIFY_URL: &str = "https://api.gumroad.com/v2/licenses/verify";

#[derive(Debug, Deserialize)]
struct VerifyResponse {
    success: bool,
    purchase: Option<Purchase>,
}

#[derive(Debug, Deserialize)]
struct Purchase {
    #[serde(default)]
    refunded: bool,
    #[serde(default)]
    disputed: bool,
    #[serde(default)]
    subscription_status: Option<String>,
}

/// What the API said, reduced to the one decision the caller needs.
#[derive(Debug, PartialEq, Eq)]
enum Decision {
    Valid,
    Invalid,
}

fn decide(response: VerifyResponse) -> Decision {
    if !response.success {
        return Decision::Invalid;
    }
    let Some(purchase) = response.purchase else {
        return Decision::Invalid;
    };
    if purchase.refunded || purchase.disputed {
        return Decision::Invalid;
    }
    if let Some(status) = purchase.subscription_status {
        // A subscription that is not active does not grant access.
        if !status.eq_ignore_ascii_case("active") {
            return Decision::Invalid;
        }
    }
    Decision::Valid
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let mut key = String::new();
    std::io::stdin()
        .read_line(&mut key)
        .map_err(|err| anyhow::anyhow!("could not read the licence key: {err}"))?;
    let key = key.trim();
    if key.is_empty() {
        anyhow::bail!("no licence key was supplied on standard input");
    }

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(20))
        .build()?;

    let response = client
        .post(VERIFY_URL)
        .form(&[
            ("product_id", PRODUCT_ID),
            ("license_key", key),
            ("increment_uses_count", "false"),
        ])
        .send()
        .await?;

    if !response.status().is_success() {
        eprintln!(
            "gumroad: the verification service answered {}",
            response.status()
        );
        std::process::exit(2);
    }

    let parsed: VerifyResponse = response.json().await?;
    match decide(parsed) {
        Decision::Valid => {
            println!("gumroad: licence is valid");
            Ok(())
        }
        Decision::Invalid => {
            eprintln!("gumroad: licence is not valid");
            std::process::exit(1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_valid_purchase_is_accepted() {
        let response = VerifyResponse {
            success: true,

            purchase: Some(Purchase {
                refunded: false,
                disputed: false,
                subscription_status: None,
            }),
        };
        assert_eq!(decide(response), Decision::Valid);
    }

    #[test]
    fn a_refunded_purchase_is_refused() {
        let response = VerifyResponse {
            success: true,

            purchase: Some(Purchase {
                refunded: true,
                disputed: false,
                subscription_status: None,
            }),
        };
        assert_eq!(decide(response), Decision::Invalid);
    }

    #[test]
    fn a_disputed_purchase_is_refused() {
        let response = VerifyResponse {
            success: true,

            purchase: Some(Purchase {
                refunded: false,
                disputed: true,
                subscription_status: None,
            }),
        };
        assert_eq!(decide(response), Decision::Invalid);
    }

    #[test]
    fn a_cancelled_subscription_is_refused() {
        let response = VerifyResponse {
            success: true,

            purchase: Some(Purchase {
                refunded: false,
                disputed: false,
                subscription_status: Some("cancelled".into()),
            }),
        };
        assert_eq!(decide(response), Decision::Invalid);
    }

    #[test]
    fn a_failed_response_is_refused() {
        let response = VerifyResponse {
            success: false,

            purchase: None,
        };
        assert_eq!(decide(response), Decision::Invalid);
    }
}
