//! D-1386. See docs/rules-notes/d1386-copy-animate.md.
use card_model::{CardType, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, layers::chars, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const ARTISAN: &str = "Name:Test Moss Artisan\nManaCost:3\nTypes:Creature Spirit Artificer\nPT:1/5\n\
T:Mode$ ChangesZone | ValidCard$ Artifact.!token+Other+YouCtrl | Origin$ Any | Destination$ Battlefield | TriggerZones$ Battlefield | Execute$ Rebuild | TriggerDescription$ Text.\n\
SVar:Rebuild:AB$ CopyPermanent | Cost$ 1 | Defined$ TriggeredCardLKICopy | RememberTokens$ True | SubAbility$ Wake\n\
SVar:Wake:DB$ AnimateAll | ValidCards$ Card.IsRemembered+nonCreature | Types$ Spirit,Artificer,Creature | Duration$ Permanent | Power$ 4 | Toughness$ 3 | SubAbility$ Clear\n\
SVar:Clear:DB$ Cleanup | ClearRemembered$ True\n\
Oracle:Whenever another nontoken artifact you control enters, you may pay {1} to copy it. Each resulting noncreature token becomes a 4/3 Spirit Artificer creature in addition to its other types.";
const CACHE: &str = "Name:Test Stone Cache\nManaCost:0\nTypes:Artifact\nOracle:";
const MOTH: &str =
    "Name:Test Iron Moth\nManaCost:0\nTypes:Artifact Creature Insect\nPT:1/2\nOracle:";
const ECHO: &str = "Name:Test Echo Field\nManaCost:1\nTypes:Enchantment\n\
R:Event$ CreateToken | ActiveZones$ Battlefield | ValidToken$ Card.YouCtrl | ReplaceWith$ More | Description$ Text.\n\
SVar:More:DB$ ReplaceToken | Type$ Amount\nOracle:Text.";
const WATCH: &str = "Name:Test Dawn Field\nManaCost:1\nTypes:Enchantment\n\
T:Mode$ ChangesZone | ValidCard$ Creature | Origin$ Any | Destination$ Battlefield | TriggerZones$ Battlefield | Execute$ Life | TriggerDescription$ Text.\n\
SVar:Life:DB$ GainLife | LifeAmount$ 2\nOracle:Text.";
const BREAK: &str = "Name:Test Shatter Cache\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";
const COPY: &str = "Name:Test Mist Mold\nManaCost:0\nTypes:Instant\nA:SP$ CopyPermanent | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[ARTISAN, CACHE, MOTH, ECHO, WATCH, BREAK, COPY], &[]),
        1386,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.cards(A, Battlefield, &["Test Moss Artisan", "Island"]);
    sc.cards(
        A,
        Hand,
        &[
            "Test Stone Cache",
            "Test Iron Moth",
            "Test Shatter Cache",
            "Test Mist Mold",
        ],
    );
    sc
}
fn tokens(s: &Script) -> Vec<ObjectId> {
    s.st.zones
        .battlefield
        .iter()
        .copied()
        .filter(|&id| s.st.object(id).is_token)
        .collect()
}
fn decide(s: &mut Script, pay: bool) {
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::PayUnlessCost);
    let want = if pay {
        OptionDesc::Accept
    } else {
        OptionDesc::Decline
    };
    s.pick("choose whether to pay", |_, o| *o == want).pay();
}
#[test]
fn animation_follows_entry_and_omits_the_original_and_future_copies() {
    let mut sc = scene();
    sc.card(A, Battlefield, "Test Dawn Field");
    let mut s = Script::new(sc.build());
    let text =
        rules_text(s.st.card_def(s.find(A, Battlefield, "Test Moss Artisan").unwrap())).join(" ");
    assert!(
        text.contains("among those tokens")
            && text.contains("4/3")
            && text.contains("Spirit")
            && text.contains("Artificer"),
        "{text}"
    );
    s.cast("Test Stone Cache").pay().pass_all();
    let cache = s.find(A, Battlefield, "Test Stone Cache").unwrap();
    decide(&mut s, true);
    assert!(s.st.stack.is_empty());
    assert!(!chars(&s.st, cache).is(CardType::Creature));
    let token = tokens(&s)[0];
    let c = chars(&s.st, token);
    assert!(
        c.is(CardType::Artifact)
            && c.is(CardType::Creature)
            && c.has_subtype("Spirit")
            && c.has_subtype("Artificer")
    );
    assert_eq!((c.power, c.toughness), (Some(4), Some(3)));
    s.cast("Test Mist Mold")
        .target_object(token)
        .pay()
        .pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(tokens(&s).len(), 2);
    let other = tokens(&s).into_iter().find(|&id| id != token).unwrap();
    assert!(!chars(&s.st, other).is(CardType::Creature));
    let saved = load_json(&save_json(&s.st)).unwrap();
    assert_eq!(chars(&saved, token).power, Some(4));
}
#[test]
fn departed_permanent_supplies_values_for_all_doubled_copies() {
    let mut sc = scene();
    sc.card(A, Battlefield, "Test Echo Field");
    let mut s = Script::new(sc.build());
    s.cast("Test Stone Cache").pay().pass_all();
    let cache = s.find(A, Battlefield, "Test Stone Cache").unwrap();
    s.cast("Test Shatter Cache")
        .target_object(cache)
        .pay()
        .pass_all();
    assert!(s.find(A, Graveyard, "Test Stone Cache").is_some());
    decide(&mut s, true);
    assert_eq!(tokens(&s).len(), 2);
    for id in tokens(&s) {
        let c = chars(&s.st, id);
        assert_eq!(c.name, "Test Stone Cache");
        assert_eq!(c.power, Some(4));
    }
}
#[test]
fn leave_creature_copies_alone_and_allow_declining_the_payment() {
    for pay in [true, false] {
        let mut s = Script::new(scene().build());
        s.cast("Test Iron Moth").pay().pass_all();
        decide(&mut s, pay);
        assert_eq!(tokens(&s).len(), usize::from(pay));
        if pay {
            let c = chars(&s.st, tokens(&s)[0]);
            assert!(c.has_subtype("Insect") && !c.has_subtype("Spirit"));
            assert_eq!(c.power, Some(1));
        }
    }
}
#[test]
fn refuse_a_lost_or_unbounded_record() {
    for bad in [
        ARTISAN.replace("RememberTokens$ True", "RememberTokens$ False"),
        ARTISAN.replace(" | SubAbility$ Clear", ""),
        ARTISAN.replace("TriggeredCardLKICopy", "Self"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
