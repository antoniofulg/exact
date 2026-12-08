//! A publisher receipt has one reading (LLP 1026 D11): `apply_release` verifies its signed
//! envelope as the receipt wrote it, and a repeated member name anywhere in it advances nothing.

use super::tests::signed_fixture;
use super::*;

#[path = "../../../update/tests/it/repeated.rs"]
mod repeated;

const PLAN: &[u8] = b"composite plan payload";
const ALGORITHM: &str = "MLDSA65-Ed25519-SHA512";
const ED_ZERO: &str = "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=";

/// The Bun-signed composite head's key id and key, a receipt carrying the head, and the
/// compatibility a binary trusting `keys` bakes for it.
struct Composite {
    key_id: String,
    key: String,
    receipt: Value,
    head: Envelope,
}

impl Composite {
    fn new() -> Self {
        let fixture: Value = serde_json::from_slice(include_bytes!(
            "../../../update/tests/it/fixtures/trust/bun-composite-head.json"
        ))
        .unwrap();
        let (key_id, key) = (
            fixture["keyId"].as_str().unwrap(),
            fixture["publicKey"].as_str().unwrap(),
        );
        let head_raw = fixture["head"].as_str().unwrap();
        let root =
            exact_update::TrustRoot::parse_table("compat.inputs.keys", [(key_id, key)]).unwrap();
        Self {
            key_id: key_id.into(),
            key: key.into(),
            receipt: json!({ "envelope": serde_json::from_str::<Value>(head_raw).unwrap() }),
            head: Envelope::parse_for(head_raw.as_bytes(), &root).unwrap(),
        }
    }

    fn compat(&self, keys: Value) -> Compat {
        Compat {
            id: self.head.stream.compatibility_id.clone(),
            inputs: json!({ "app": self.head.app_id, "trust": "production", "keys": keys, "store": { "L": "A" } }),
            channel: self.head.stream.channel.clone(),
            activate: "next-launch".into(),
            target: "aarch64-apple-ios".into(),
            embedded: json!({
                "seq": 0, "genesis": true, "entryDigest": null,
                "plan": { "sha256": self.head.plan.sha256, "bytes": self.head.plan.bytes },
                "assets": []
            }),
            ..Compat::default()
        }
    }

    fn trusted(&self) -> Compat {
        self.compat(json!({ self.key_id.as_str(): self.key }))
    }
}

#[test]
fn composite_release_receipt_verifies_and_refuses_mixed_or_wrong_kind() {
    let composite = Composite::new();
    let receipt = serde_json::to_vec(&composite.receipt).unwrap();

    let mut ok = composite.trusted();
    apply_release(&mut ok, &receipt, PLAN).unwrap();
    assert_eq!(ok.embedded["seq"], 1);
    assert_eq!(ok.embedded["genesis"], false);

    let mut mixed =
        composite.compat(json!({ "a": ED_ZERO, composite.key_id.as_str(): composite.key }));
    let err = apply_release(&mut mixed, &receipt, PLAN).unwrap_err();
    assert!(err.contains("holds keys of two kinds"), "{err}");

    let mut ed_only = composite.compat(json!({ composite.key_id.as_str(): ED_ZERO }));
    let err = apply_release(&mut ed_only, &receipt, PLAN).unwrap_err();
    assert_eq!(err, "the signature carries no ed25519 member");

    let mut ed_receipt = composite.receipt.clone();
    ed_receipt["envelope"]["signature"] =
        json!({ "keyId": composite.key_id, "ed25519": "A".repeat(86) + "==" });
    let err = apply_release(
        &mut composite.trusted(),
        &serde_json::to_vec(&ed_receipt).unwrap(),
        PLAN,
    )
    .unwrap_err();
    assert!(err.contains(ALGORITHM), "{err}");
}

#[test]
fn a_receipt_repeating_its_composite_signature_advances_nothing() {
    let composite = Composite::new();
    let receipt = composite.receipt.to_string();
    let signature = composite.receipt["envelope"]["signature"][ALGORITHM]
        .as_str()
        .unwrap();
    let forged = signature.replacen(
        &signature[..1],
        if signature.starts_with('A') { "B" } else { "A" },
        1,
    );
    // A reader keeping the last value would verify the good signature.
    let repeated = receipt.replacen(
        &format!("\"{ALGORITHM}\":"),
        &format!("\"{ALGORITHM}\":\"{forged}\",\"{ALGORITHM}\":"),
        1,
    );
    assert_ne!(repeated, receipt);
    let mut compat = composite.trusted();
    let err = apply_release(&mut compat, repeated.as_bytes(), PLAN).unwrap_err();
    assert!(
        err.starts_with(&format!(
            "publisher receipt is not JSON: the member name \"{ALGORITHM}\" repeats"
        )),
        "{err}"
    );
    assert_eq!(
        compat,
        composite.trusted(),
        "the embedded sequence did not advance"
    );
}

#[test]
fn a_receipt_repeating_any_member_anywhere_advances_nothing() {
    let composite = Composite::new();
    let (ed_compat, ed_receipt, ed_plan) = signed_fixture();
    for (compat, receipt, plan) in [
        (
            composite.trusted(),
            composite.receipt.clone(),
            PLAN.to_vec(),
        ),
        (ed_compat, ed_receipt, ed_plan),
    ] {
        apply_release(&mut compat.clone(), receipt.to_string().as_bytes(), &plan).unwrap();
        for spelling in repeated::repeated_member_spellings(&receipt) {
            let mut refused = compat.clone();
            let err = apply_release(&mut refused, spelling.as_bytes(), &plan).unwrap_err();
            assert!(err.contains("repeats"), "{spelling}: {err}");
            assert_eq!(refused, compat, "{spelling}");
        }
    }
}

#[test]
fn a_receipt_indented_as_the_publisher_writes_it_has_the_compact_answers() {
    // `scripts/publisher.mjs` writes its record indented, the envelope with it.
    let (compat, receipt, plan) = signed_fixture();
    let answer = |receipt: &str| {
        let mut compat = compat.clone();
        apply_release(&mut compat, receipt.as_bytes(), &plan).map(|()| compat)
    };
    let advanced = answer(&serde_json::to_string_pretty(&receipt).unwrap()).unwrap();
    assert_eq!(advanced, answer(&receipt.to_string()).unwrap());
    // The bound is the served head's, so an indented copy past it is judged as the head would be.
    for (members, over) in [(4_000, false), (7_000, true)] {
        let mut padded = receipt.clone();
        padded["envelope"]["pad"] = json!(vec![json!({ "a": [0] }); members]);
        let indented = serde_json::to_string_pretty(&padded).unwrap();
        assert!(indented.len() > exact_update::MAX_ENVELOPE_BYTES);
        let err = answer(&indented).unwrap_err();
        assert_eq!(err, answer(&padded.to_string()).unwrap_err());
        assert_eq!(err.ends_with("; the most is 65536"), over, "{err}");
    }
    // A composite head verifies only as its canonical bytes, which an indented copy is not.
    let composite = Composite::new();
    let indented = serde_json::to_string_pretty(&composite.receipt).unwrap();
    let err = apply_release(&mut composite.trusted(), indented.as_bytes(), PLAN).unwrap_err();
    assert!(err.contains("requires canonical envelope bytes"), "{err}");
}

#[test]
fn desktop_artifact_graph_requires_fold_accents_only_when_plan_calls_it() {
    let plain = contract::compile("component A\n  view\n    text \"plain\"\n").unwrap();
    let fold = contract::compile("component A\n  view\n    text foldAccents(\"é\")\n").unwrap();
    for (platform, target) in [
        ("linux", "x86_64-unknown-linux-gnu"),
        ("windows", "x86_64-pc-windows-msvc"),
    ] {
        let inputs = json!({ "platform": platform });
        let plain_graph = artifact_graph(&plain, &inputs, &[], false, target).unwrap();
        assert_eq!(
            plain_graph["artifacts"][0]["requires"].get("linkedUses"),
            None,
            "{platform}"
        );
        let fold_graph = artifact_graph(&fold, &inputs, &[], false, target).unwrap();
        assert_eq!(
            fold_graph["artifacts"][0]["requires"]["linkedUses"],
            json!(["fold_accents"]),
            "{platform}"
        );
    }
}
