//! D-1840. CR 603.7, 603.10a, 608.2h and 707.2.
use card_model::{Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response,
    layers::chars,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Graveyard, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SAGE: &str = "Name:Test Sun Sage\nManaCost:2\nTypes:Creature Elf\nPT:1/2\n\
 S:Mode$ Continuous | Affected$ Permanent.Fox+YouOwn | AffectedZone$ Hand | AddKeyword$ Evoke:G | Description$ Text.\n\
 T:Mode$ Sacrificed | ValidCard$ Fox.!token | ValidPlayer$ You | Execute$ Echo | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
 SVar:Echo:DB$ CopyPermanent | Defined$ TriggeredCardLKICopy | PumpKeywords$ Haste | PumpDuration$ EOT | RememberTokens$ True | SubAbility$ Later\n\
 SVar:Later:DB$ DelayedTrigger | Mode$ Phase | Phase$ End of Turn | ValidPlayer$ You | Execute$ Price | RememberObjects$ Remembered | TriggerDescription$ Text. | SubAbility$ Forget\n\
 SVar:Price:DB$ SacrificeAll | Defined$ DelayTriggerRememberedLKI | UnlessCost$ R | UnlessPayer$ You\n\
 SVar:Forget:DB$ Cleanup | ClearRemembered$ True\n\
 Oracle:Fox permanent spells you cast from your hand have evoke {G}.";
const FOX: &str = "Test Mist Fox";
const CUB: &str =
    "Name:Test Mist Fox\nManaCost:4\nTypes:Creature Fox\nPT:2/1\nK:Flash\nOracle:Flash";
const TWIN: &str = "Name:Test Morning Twins\nManaCost:3\nTypes:Enchantment\nR:Event$ CreateToken | ActiveZones$ Battlefield | ValidToken$ Card.YouCtrl | ReplaceWith$ Twice | Description$ Text.\nSVar:Twice:DB$ ReplaceToken | Type$ Amount\nOracle:Text.";
const END: &str = "Name:Test Frost\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> (Scenario, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[SAGE, CUB, TWIN, END], &[]),
        1840,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    let grant = sc.card(A, Battlefield, "Test Sun Sage");
    sc.card(A, Hand, FOX);
    sc.card(A, Battlefield, "Forest");
    (sc, grant)
}
fn until(s: &mut Script, p: PlayerId, step: Step) {
    for _ in 0..100 {
        if s.st.turn.active == p && s.st.turn.step == step && s.kind() == ChoiceKind::Priority {
            return;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(Vec::new()))
            }
            k => panic!("{k:?}"),
        };
    }
    panic!("missing step")
}
#[test]
fn copied_sacrifice_has_temporary_haste_and_one_later_payment() {
    for pay in [true, false] {
        let (mut sc, grant) = scene();
        sc.card(A, Battlefield, "Mountain");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(grant)).join(" ");
        assert!(
            text.contains("haste") && text.contains("unless you pay {R}"),
            "{text}"
        );
        s.cast_with(FOX).pay().pass_all().pass_all();
        assert!(s.find(A, Graveyard, FOX).is_some());
        let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut restored] {
            g.pass_all();
            let token = g.find(A, Battlefield, FOX).unwrap();
            assert!(g.st.object(token).is_token && chars(&g.st, token).has(Keyword::Haste));
            assert_eq!(g.st.delayed.len(), 1);
            assert_eq!(g.st.delayed[0].objects, vec![token]);
            until(g, A, Step::End);
            g.pass_all();
            if pay {
                g.pick("pay", |_, o| matches!(o, OptionDesc::Accept)).pay();
            } else {
                g.pick("decline", |_, o| matches!(o, OptionDesc::Decline));
            }
            assert_eq!(g.st.still_there(token), pay);
            assert!(g.st.delayed.is_empty() && g.st.stack.is_empty());
            until(g, B, Step::Upkeep);
            if pay {
                assert!(!chars(&g.st, token).has(Keyword::Haste));
            }
            g.st.check_invariants().unwrap();
        }
        assert_eq!(s.st.state_hash(), restored.st.state_hash());
    }
}
#[test]
fn one_unpaid_trigger_sacrifices_all_replacement_copies_even_after_source_departure() {
    let (mut sc, grant) = scene();
    sc.card(A, Battlefield, "Test Morning Twins");
    sc.card(A, Hand, "Test Frost");
    let before = sc.card(A, Battlefield, FOX);
    let mut s = Script::new(sc.build());
    s.cast_with(FOX).pay().pass_all().pass_all();
    s.cast("Test Frost")
        .target_object(grant)
        .pass_all()
        .pass_all();
    assert_eq!(s.st.delayed.len(), 1);
    let tokens = s.st.delayed[0].objects.clone();
    assert_eq!(tokens.len(), 2);
    assert!(
        tokens
            .iter()
            .all(|&id| s.st.object(id).is_token && chars(&s.st, id).has(Keyword::Haste))
    );
    until(&mut s, A, Step::End);
    s.pass_all();
    assert!(tokens.iter().all(|&id| !s.st.still_there(id)));
    assert!(s.st.still_there(before));
}
#[test]
fn a_flash_cast_waits_for_the_controllers_next_end_step() {
    let (mut sc, _) = scene();
    sc.turn(B, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    s.pass();
    s.cast_with(FOX).pay().pass_all().pass_all().pass_all();
    let token = s.find(A, Battlefield, FOX).unwrap();
    until(&mut s, B, Step::End);
    assert!(s.st.stack.is_empty() && s.st.still_there(token));
    until(&mut s, A, Step::End);
    assert_eq!(s.st.stack.len(), 1);
    assert!(!chars(&s.st, token).has(Keyword::Haste));
    s.pass_all();
    assert!(!s.st.still_there(token));
}

#[test]
fn destroying_the_permanent_does_not_trigger_a_copy() {
    let (mut sc, _) = scene();
    sc.card(A, Hand, "Test Frost");
    let old = sc.card(A, Battlefield, FOX);
    let mut s = Script::new(sc.build());
    s.cast("Test Frost").target_object(old).pass_all();
    assert!(s.st.stack.is_empty() && s.st.delayed.is_empty());
}
#[test]
fn unsupported_duration_payment_or_memory_stays_blocked() {
    for bad in [
        SAGE.replace("PumpDuration$ EOT", "PumpDuration$ Permanent"),
        SAGE.replace("UnlessPayer$ You", "UnlessPayer$ Opponent"),
        SAGE.replace("UnlessCost$ R", "UnlessCost$ X"),
        SAGE.replace("RememberTokens$ True", "RememberTokens$ False"),
        SAGE.replace(
            "ValidPlayer$ You | Execute$ Price",
            "ValidPlayer$ Player | Execute$ Price",
        ),
        SAGE.replace("ClearRemembered$ True", "ClearRemembered$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
