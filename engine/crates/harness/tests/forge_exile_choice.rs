//! D-956. See docs/rules-notes/d956-exile-choice.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, layers::chars, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Night Coffer";
const CALL: &str = "Test Violet Bid";
const BODY: &str = "Test Violet Bear";
const COFFER: &str = "Name:Test Night Coffer\nManaCost:0\nTypes:Artifact\n\
 T:Mode$ ChangesZone | ValidCard$ Card.Self | Origin$ Any | Destination$ Battlefield | Execute$ Gather | TriggerDescription$ Text.\n\
 SVar:Gather:DB$ Dig | DigNum$ 1 | ChangeNum$ All | Defined$ Player | DestinationZone$ Exile | RememberChanged$ True | SubAbility$ Offer\n\
 SVar:Offer:DB$ Effect | RememberObjects$ Remembered | StaticAbilities$ Price | Triggers$ Spells,Lands | SubAbility$ Forget\n\
 SVar:Price:Mode$ Continuous | Affected$ Card.IsRemembered | AffectedZone$ Exile | MayPlay$ True | MayPlayAltManaCost$ PayLife<ConvertedManaCost> | Description$ Text.\n\
 SVar:Spells:Mode$ SpellCast | ValidCard$ Card.IsRemembered | ValidActivatingPlayer$ You | TriggerZones$ Command | Execute$ End | Static$ True\n\
 SVar:Lands:Mode$ LandPlayed | ValidCard$ Land.IsRemembered | TriggerZones$ Command | Execute$ End | Static$ True\n\
 SVar:End:DB$ ChangeZone | Origin$ Command | Destination$ Exile\n\
 SVar:Forget:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";
const BID: &str = "Name:Test Violet Bid\nManaCost:3 U\nTypes:Instant\nA:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 2 | SpellDescription$ Text.\nOracle:Text.";
const BEAR: &str = "Name:Test Violet Bear\nManaCost:1 G\nTypes:Creature Bear\nPT:2/2\nOracle:";
const STOP: &str = "Name:Test Violet Gate\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const DROP: &str = "Name:Test Violet Crack\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";

fn setup(coffer: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[coffer, BID, BEAR, STOP, DROP], &[]),
        956,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PostcombatMain);
    sc
}
fn offer(s: &mut Script) {
    s.cast(NAME).pass_all().pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
}
fn land(s: &Script, id: ObjectId) -> bool {
    s.has(|_, o| matches!(o,OptionDesc::ExileChoiceLand{card,..} if *card==id))
}
#[test]
fn cr_118_9d_foreign_spell_consumes_the_same_permission_as_a_land() {
    let mut sc = setup(COFFER);
    let source = sc.card(A, Hand, NAME);
    sc.card(A, Hand, "Test Violet Crack");
    sc.card(B, Hand, "Test Violet Gate");
    sc.card(B, Library, CALL);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(source)).join(" ");
    assert!(
        text.contains("one of those cards") && text.contains("paying life"),
        "{text}"
    );
    offer(&mut s);
    let left = s.find(A, Exile, "Forest").unwrap();
    assert!(land(&s, left));
    assert!(s.can_cast_with(CALL) && !s.can_cast(CALL));
    s.cast("Test Violet Crack").target(NAME).pass_all();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.cast_with(CALL).target_player(B);
        assert_eq!(g.st.player(A).life, 36);
        assert_eq!(g.st.player(B).life, 40);
        g.pass().cast("Test Violet Gate").target(CALL).pass_all();
        assert!(g.find(B, Graveyard, CALL).is_some());
        assert!(!land(g, left));
        assert_eq!(g.st.object(left).zone, Exile);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn cr_305_play_a_foreign_land_instead_of_casting_any_spell() {
    let mut sc = setup(COFFER);
    sc.card(A, Hand, NAME);
    sc.card(A, Hand, "Forest");
    sc.card(A, Library, CALL);
    let mut s = Script::new(sc.build());
    offer(&mut s);
    let offered = s.find(B, Exile, "Forest").unwrap();
    assert!(land(&s, offered) && s.can_cast_with(CALL));
    s.pick(
        "foreign land",
        |_, o| matches!(o,OptionDesc::ExileChoiceLand{card,..} if *card==offered),
    );
    let land = s.find(B, Battlefield, "Forest").unwrap();
    assert_eq!(chars(&s.st, land).controller, A);
    assert_eq!(s.st.player(A).life, 40);
    assert_eq!(s.st.player(A).lands_played_this_turn, 1);
    assert!(!s.can_cast_with(CALL));
    assert!(!s.has(|_, o| matches!(o, OptionDesc::PlayLand { .. })));
}

#[test]
fn cr_611_2c_earlier_and_later_resolutions_keep_their_own_plays() {
    let mut sc = setup(COFFER);
    sc.cards(A, Hand, &[NAME, NAME]);
    sc.cards(A, Library, &[BODY, CALL]);
    sc.cards(B, Library, &[CALL, BODY]);
    let mut s = Script::new(sc.build());
    offer(&mut s);
    let first = s.find(A, Exile, CALL).unwrap();
    let partner = s.find(B, Exile, BODY).unwrap();
    offer(&mut s);
    let second = s.find(A, Exile, BODY).unwrap();
    s.pick(
        "first set",
        |_, o| matches!(o,OptionDesc::CastWith{card,..} if *card==first),
    )
    .target_player(B);
    assert!(!s.can_cast_with(BODY));
    s.pass_all();
    assert!(s.has(|_, o| matches!(o,OptionDesc::CastWith{card,..} if *card==second)));
    assert!(!s.has(|_, o| matches!(o,OptionDesc::CastWith{card,..} if *card==partner)));
    s.cast_with(BODY).pass_all();
    assert!(!s.can_cast_with(CALL));
    assert_eq!(s.st.player(A).life, 34);
}
#[test]
fn cr_119_4_life_and_turn_limits_still_apply() {
    for life in [3, 4] {
        let mut sc = setup(COFFER);
        sc.card(A, Hand, NAME);
        sc.card(A, Library, CALL);
        sc.st.players[A.index()].life = life;
        let mut s = Script::new(sc.build());
        offer(&mut s);
        assert_eq!(s.can_cast_with(CALL), life >= 4);
        s.pass_all();
        assert!(s.st.turn.step == Step::End);
        let id = s.find(B, Exile, "Forest").unwrap();
        assert!(!land(&s, id));
        s.pass_all().pass();
        assert!(!s.can_cast_with(CALL));
    }
}
#[test]
fn cr_118_9_the_same_permission_may_instead_waive_mana() {
    let free = COFFER
        .replace(
            "MayPlayAltManaCost$ PayLife<ConvertedManaCost>",
            "MayPlayWithoutManaCost$ True",
        )
        .replace("Defined$ Player", "Defined$ Opponent");
    let mut sc = setup(&free);
    sc.card(A, Hand, NAME);
    sc.card(B, Library, BODY);
    let mut s = Script::new(sc.build());
    offer(&mut s);
    assert!(s.find(A, Exile, "Forest").is_none());
    s.cast_with(BODY).pass_all();
    assert_eq!(s.st.player(A).life, 40);
    let id = s.find(B, Battlefield, BODY).unwrap();
    assert_eq!(chars(&s.st, id).controller, A);
}
#[test]
fn one_grant_requires_both_watchers_on_the_same_set() {
    for bad in [
        COFFER.replace("Triggers$ Spells,Lands", "Triggers$ Spells"),
        COFFER.replace("Land.IsRemembered", "Land"),
        COFFER.replace("Static$ True", "Static$ False"),
        COFFER.replace("PayLife<ConvertedManaCost>", "PayLife<1>"),
        COFFER.replace("Origin$ Command", "Origin$ Battlefield"),
        COFFER.replace("ClearRemembered$ True", "ClearRemembered$ False"),
        COFFER.replace(
            "RememberObjects$ Remembered",
            "RememberObjects$ Remembered | Duration$ Permanent",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
