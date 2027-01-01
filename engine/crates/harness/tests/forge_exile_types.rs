//! D-957. See docs/rules-notes/d957-exile-types.md.
use card_model::{AbilityDef, AltCost, AltKind, CardType, ExileChoice, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response, layers::chars,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Crystal Feast";
const PAIR: &str = "Test Silver Bell";
const BODY: &str = "Test Silver Frog";
const TOOL: &str = "Test Silver Ring";
const LAND: &str = "Test Silver Lake";
const CALL: &str = "Test Silver Dart";

fn feast(n: u32) -> String {
    let mut s = format!(
        "Name:Test Crystal Feast\nTypes:Sorcery\nManaCost:0\n\
 A:SP$ Dig | DigNum$ {n} | Defined$ You | DestinationZone$ Exile | ChangeNum$ All | RememberChanged$ True | SubAbility$ Shore | SpellDescription$ Text.\n\
 SVar:Shore:DB$ ChangeZone | Origin$ Exile | Destination$ Battlefield | ChangeType$ Land.IsRemembered | Hidden$ True | ForgetChanged$ True | SubAbility$ Offer\n\
 SVar:Offer:DB$ Effect | StaticAbilities$ Ka,Kb,Kc,Kd,Ke,Kf,Kg,Kh | ForgetOnMoved$ Exile | RememberObjects$ RememberedCard | SubAbility$ Done\n\
 SVar:Done:DB$ Cleanup | ClearRemembered$ True\n"
    );
    for (id, kind) in ('a'..='h').zip([
        "Sorcery",
        "Artifact",
        "Kindred",
        "Creature",
        "Enchantment",
        "Battle",
        "Planeswalker",
        "Instant",
    ]) {
        s += &format!(
            "SVar:K{id}:Mode$ Continuous | AffectedZone$ Exile | Affected$ {kind}.YouCtrl+IsRemembered | MayPlayText$ {kind} | MayPlayLimit$ 1 | MayPlayWithoutManaCost$ True | MayPlay$ True\n"
        );
    }
    s + "Oracle:For each nonland card type, you may cast a spell of that type."
}
fn setup(n: u32) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[
                &feast(n),
                "Name:Test Silver Bell\nTypes:Artifact Creature Construct\nManaCost:7\nPT:4/3\nOracle:",
                "Name:Test Silver Frog\nTypes:Creature Frog\nManaCost:2 U\nPT:1/1\nOracle:",
                "Name:Test Silver Ring\nTypes:Artifact\nManaCost:2\nOracle:",
                "Name:Test Silver Lake\nTypes:Artifact Land\nManaCost:no cost\n\
 R:Event$ Moved | ValidCard$ Card.Self | Destination$ Battlefield | ReplacementResult$ Updated | ReplaceWith$ Rest | Description$ Text.\n\
 SVar:Rest:DB$ Tap | Defined$ Self | ETB$ True\nOracle:Text.",
                "Name:Test Silver Dart\nTypes:Instant\nManaCost:2 R\nA:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 2 | SpellDescription$ Text.\nOracle:Text.",
                "Name:Test Silver Ward\nTypes:Instant\nManaCost:0\nA:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.",
            ],
            &[],
        ),
        957,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    sc.card(A, Hand, NAME);
    sc.turn(A, Step::PostcombatMain);
    sc
}
fn grant(s: &Script, o: &OptionDesc, id: ObjectId, t: CardType) -> bool {
    matches!(o,OptionDesc::CastWith{card,ability,..} if *card==id &&
 matches!(s.st.catalog.ability(*ability),AbilityDef::AlternativeCost(AltCost{
 kind:AltKind::ExileChoice(ExileChoice::SpellType(kind)),..}) if *kind==t))
}

#[test]
fn cr_305_4_optional_land_is_during_resolution_and_retains_the_spell_permissions() {
    let mut sc = setup(4);
    sc.st.players[A.index()].lands_played_this_turn = 1;
    sc.cards(A, Library, &[LAND, "Forest", PAIR, CALL]);
    let earlier = sc.card(A, Exile, "Island");
    let mut s = Script::new(sc.build());
    s.cast(NAME);
    let text = rules_text(s.st.card_def(s.st.stack[0].id)).join(" ");
    assert!(
        text.contains("put a land")
            && text.contains("for each nonland card type")
            && text.matches("without paying").count() == 1,
        "{text}"
    );
    s.pass_all();
    assert_eq!(
        s.kind(),
        ChoiceKind::ChooseFrom {
            owner: A,
            zone: Exile
        }
    );
    assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 1 });
    assert_eq!(s.options().len(), 2);
    assert!(!s.has(|_, o| matches!(o,OptionDesc::Card{card} if *card==earlier)));
    let hash = s.st.state_hash();
    assert!(engine_core::step(&mut s.st, Response::Pick(vec![0, 1])).is_err());
    assert_eq!(s.st.state_hash(), hash);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        let land = g.find(A, Exile, LAND).unwrap();
        g.pick(
            "land",
            |_, o| matches!(o,OptionDesc::Card{card} if *card==land),
        );
        let on = g.find(A, Battlefield, LAND).unwrap();
        assert!(g.st.object(on).tapped);
        assert_eq!(g.st.player(A).lands_played_this_turn, 1);
        assert!(g.can_cast_with(PAIR) && g.can_cast_with(CALL));
        assert!(!g.can_cast(PAIR));
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn cr_601_2b_choose_which_of_two_types_pays_for_a_multityped_spell() {
    for kind in [CardType::Creature, CardType::Artifact] {
        let mut sc = setup(5);
        sc.cards(A, Library, &[LAND, PAIR, BODY, TOOL, CALL]);
        let mut s = Script::new(sc.build());
        s.cast(NAME).pass_all().respond(Response::Pick(vec![]));
        assert!(!s.can_cast_with(LAND));
        assert!(!s.has(|_, o| matches!(
            o,
            OptionDesc::PlayLand { .. } | OptionDesc::ExileChoiceLand { .. }
        )));
        let bell = s.find(A, Exile, PAIR).unwrap();
        s.pick("choose type", |g, o| grant(g, o, bell, kind));
        let spell = chars(&s.st, s.st.stack[0].id);
        assert!(spell.is(CardType::Artifact) && spell.is(CardType::Creature));
        assert!(s.can_cast_with(CALL));
        assert!(!s.can_cast_with(BODY) && !s.can_cast_with(TOOL));
        s.pass_all();
        assert_eq!(s.can_cast_with(BODY), kind == CardType::Artifact);
        assert_eq!(s.can_cast_with(TOOL), kind == CardType::Creature);
        s.cast_with(if kind == CardType::Artifact {
            BODY
        } else {
            TOOL
        })
        .pass_all();
        s.cast_with(CALL).target_player(B).pass_all();
        assert_eq!(s.st.player(B).life, 38);
    }
}

#[test]
fn cr_611_2c_second_resolution_and_countered_spell_do_not_share_a_limit() {
    let mut sc = setup(2);
    sc.card(A, Hand, NAME);
    sc.card(B, Hand, "Test Silver Ward");
    sc.cards(A, Library, &[BODY, BODY, PAIR, PAIR]);
    let mut s = Script::new(sc.build());
    s.cast(NAME).pass_all().cast(NAME).pass_all();
    let first = s.find(A, Exile, PAIR).unwrap();
    s.pick("creature", |g, o| grant(g, o, first, CardType::Creature))
        .pass()
        .cast("Test Silver Ward")
        .target(PAIR)
        .pass_all();
    let second = s.find(A, Exile, PAIR).unwrap();
    assert!(!s.has(|g, o| grant(g, o, second, CardType::Creature)));
    assert!(s.has(|g, o| grant(g, o, second, CardType::Artifact)));
    s.cast_with(PAIR).pass_all().cast_with(BODY).pass_all();
    assert!(!s.can_cast_with(BODY));
}

#[test]
fn cr_117_1_only_instants_at_end_and_neither_on_a_later_turn() {
    let mut sc = setup(2);
    sc.cards(A, Library, &[BODY, CALL]);
    let mut s = Script::new(sc.build());
    s.cast(NAME).pass_all().pass_all();
    assert_eq!(s.st.turn.step, Step::End);
    assert!(s.can_cast_with(CALL) && !s.can_cast_with(BODY));
    s.pass_all().pass();
    assert!(!s.can_cast_with(CALL));
}
#[test]
fn reject_wrong_type_or_amount_missing_or_extra_rules_and_different_scope() {
    let f = feast(3);
    for bad in [
        f.replace(",Kh", ""),
        f.replace(",Kh", ",Kg"),
        f.replace("MayPlayLimit$ 1", "MayPlayLimit$ 2"),
        f.replace("Creature.YouCtrl", "Artifact.YouCtrl"),
        f.replace(
            "MayPlayWithoutManaCost$ True",
            "MayPlayWithoutManaCost$ False",
        ),
        f.replace("For each", "Choose a creature type. For each"),
        f.replace("Battle", "Land"),
        f.replace("Land.IsRemembered", "Land"),
        f.replace("RememberedCard", "Remembered"),
        f.replace("ForgetOnMoved$ Exile", "ForgetOnMoved$ Hand"),
        f.replace(
            "ClearRemembered$ True",
            "ClearRemembered$ True | Optional$ True",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
