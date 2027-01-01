//! D-2349. All damage sources, one linked recipient choice.
use card_model::{ChoiceOf, Chosen, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Blazing Lizard";
const LIZARD:&str="Name:Test Blazing Lizard
ManaCost:0
Types:Creature Lizard
PT:1/6
K:ETBReplacement:Other:Select
SVar:Select:DB$ ChoosePlayer | Defined$ You | Choices$ Player | SpellDescription$ Text.
R:Event$ DamageDone | ActiveZones$ Battlefield | ValidSource$ Card,Emblem | ValidTarget$ Permanent.ChosenCtrl,Player.Chosen | ReplaceWith$ Raise | Description$ Text.
SVar:Raise:DB$ ReplaceEffect | VarName$ DamageAmount | VarValue$ N
SVar:N:ReplaceCount$DamageAmount/Twice
Oracle:As this creature enters, choose a player. Damage to the chosen player or a permanent they control is doubled.";
const SPARK: &str = "Name:Test Crimson Spark\nManaCost:0\nTypes:Instant\nA:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 2 | SpellDescription$ Text.\nOracle:Text.";
const SPLIT: &str = "Name:Test Crimson Dust\nManaCost:0\nTypes:Instant\nA:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 4 | TargetMin$ 1 | TargetMax$ 3 | DividedAsYouChoose$ 4 | SpellDescription$ Text.\nOracle:Text.";
const GUARD: &str = "Name:Test Crimson Guard\nManaCost:0\nTypes:Instant\nA:SP$ PreventDamage | ValidTgts$ Any | Amount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const CUB: &str = "Name:Test Crimson Cub\nManaCost:1\nTypes:Creature Bear\nPT:1/8\nOracle:";
const RECALL: &str = "Name:Test Crimson Return\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const TAKE: &str = "Name:Test Crimson Theft\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const CLONE: &str = "Name:Test Crimson Mirror\nManaCost:0\nTypes:Instant\nA:SP$ CopyPermanent | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const SHIFTER: &str = "Name:Test Pale Shifter
ManaCost:0
Types:Creature Shapeshifter
PT:1/3
K:ETBReplacement:Other:Pick
SVar:Pick:DB$ ChoosePlayer | Defined$ You | Choices$ Player | SpellDescription$ Text.
A:AB$ Clone | Cost$ 0 | ValidTgts$ Creature | SpellDescription$ Text.
Oracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(
            &[
                LIZARD, SPARK, SPLIT, GUARD, CUB, RECALL, TAKE, CLONE, SHIFTER,
            ],
            &[],
        ),
        2349,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 10);
    }
    sc.card(A, Hand, NAME);
    sc.cards(A, Hand, &["Test Crimson Spark"; 4]);
    sc
}
fn choose(s: &mut Script, player: PlayerId) {
    assert!(matches!(
        s.kind(),
        ChoiceKind::Choose {
            what: ChoiceOf::Player,
            ..
        }
    ));
    assert_eq!(s.options().len(), 3);
    s.pick("entry choice", |_, o| *o == OptionDesc::Player { player });
}
fn cast(s: &mut Script, player: PlayerId) -> ObjectId {
    s.cast(NAME).pay().pass_all();
    choose(s, player);
    let id = s.find(A, Battlefield, NAME).unwrap();
    let view = player_view(&s.st, C);
    assert_eq!(
        view.battlefield.iter().find(|o| o.id == id).unwrap().chosen,
        [Chosen::Player(player.0)]
    );
    id
}
fn hit(s: &mut Script, p: PlayerId) {
    s.cast("Test Crimson Spark").target_player(p).pass_all();
}
#[test]
fn assign_first_then_scale_player_and_permanent_damage_independently() {
    let mut sc = scene();
    let cub = sc.card(B, Battlefield, "Test Crimson Cub");
    sc.card(A, Hand, "Test Crimson Dust");
    let mut s = Script::new(sc.build());
    let source = cast(&mut s, B);
    let text = rules_text(s.st.card_def(source)).join(" ");
    assert!(
        text.contains("chosen player or a permanent they control"),
        "{text}"
    );
    s.cast("Test Crimson Dust")
        .target_player(C)
        .target_player(B)
        .target_object(cub)
        .respond(Response::Allocate(vec![1, 2, 1]))
        .pay()
        .pass_all();
    assert_eq!(s.st.player(C).life, 39);
    assert_eq!(s.st.player(B).life, 36);
    assert_eq!(s.st.object(cub).damage_marked, 2);
}
#[test]
fn the_chosen_player_stays_fixed_while_permanents_change_hands() {
    let mut sc = scene();
    let cub = sc.card(B, Battlefield, "Test Crimson Cub");
    sc.card(A, Hand, "Test Crimson Theft");
    sc.card(C, Hand, "Test Crimson Theft");
    let mut s = Script::new(sc.build());
    let source = cast(&mut s, B);
    s.cast("Test Crimson Spark").target_object(cub).pass_all();
    assert_eq!(s.st.object(cub).damage_marked, 4);
    s.cast("Test Crimson Theft").target_object(cub).pass_all();
    s.cast("Test Crimson Spark").target_object(cub).pass_all();
    assert_eq!(s.st.object(cub).damage_marked, 6);
    s.pass()
        .pass()
        .cast("Test Crimson Theft")
        .target_object(source)
        .pass_all();
    hit(&mut s, B);
    hit(&mut s, C);
    assert_eq!((s.st.player(B).life, s.st.player(C).life), (36, 38));
}
#[test]
fn self_damage_and_prevention_are_ordered_by_the_recipient_after_reload() {
    let mut sc = scene();
    sc.card(A, Hand, "Test Crimson Guard");
    let mut s = Script::new(sc.build());
    let id = cast(&mut s, A);
    s.cast("Test Crimson Guard").target_player(A).pass_all();
    hit(&mut s, A);
    assert_eq!((s.kind(), s.who()), (ChoiceKind::ChooseReplacement, A));
    for double_first in [false, true] {
        let mut g = Script::new(load_json(&save_json(&s.st)).unwrap());
        g.pick("order", |_, o| {
            matches!(o,OptionDesc::Replacement{source,..} if *source==id) == double_first
        });
        assert_eq!(g.st.player(A).life, if double_first { 37 } else { 38 });
    }
}
#[test]
fn reentry_and_a_new_copy_choose_afresh() {
    let mut sc = scene();
    sc.cards(A, Hand, &["Test Crimson Return", "Test Crimson Mirror"]);
    let mut s = Script::new(sc.build());
    let first = cast(&mut s, B);
    s.cast("Test Crimson Mirror")
        .target_object(first)
        .pass_all();
    choose(&mut s, C);
    hit(&mut s, B);
    hit(&mut s, C);
    assert_eq!((s.st.player(B).life, s.st.player(C).life), (36, 36));
    s.cast("Test Crimson Return")
        .target_object(first)
        .pass_all();
    s.cast(NAME).pay().pass_all();
    choose(&mut s, A);
    hit(&mut s, B);
    hit(&mut s, A);
    assert_eq!((s.st.player(B).life, s.st.player(A).life), (34, 36));
}
#[test]
fn becoming_a_copy_cannot_read_an_unrelated_choice() {
    let mut sc = scene();
    sc.card(A, Hand, "Test Pale Shifter");
    let mut s = Script::new(sc.build());
    let first = cast(&mut s, B);
    s.cast("Test Pale Shifter").pay().pass_all();
    choose(&mut s, C);
    s.activate("Test Pale Shifter")
        .target_object(first)
        .pay()
        .pass_all();
    hit(&mut s, C);
    hit(&mut s, B);
    assert_eq!((s.st.player(B).life, s.st.player(C).life), (36, 38));
}
#[test]
fn reject_unlinked_recipients_wrong_zones_and_unsupported_operations() {
    for (from, to) in [
        ("K:ETBReplacement:Other:Select\n", ""),
        ("Choices$ Player", "Choices$ Player.Opponent"),
        ("Permanent.ChosenCtrl", "Permanent.OppCtrl"),
        ("ActiveZones$ Battlefield", "ActiveZones$ Graveyard"),
        ("DamageAmount/Twice", "DamageAmount/Plus.1"),
    ] {
        assert!(
            !forge_test_blockers(&LIZARD.replace(from, to)).is_empty(),
            "{to}"
        );
    }
}

// D-2625. The recipient follows the Aura's current attachment.
const COAL:&str="Name:Test Coal Seal
ManaCost:0
Types:Enchantment Aura Curse
K:Enchant:Player
R:Event$ DamageDone | ActiveZones$ Battlefield | ValidTarget$ Player.EnchantedBy | ReplaceWith$ Raise
SVar:Raise:DB$ ReplaceEffect | VarName$ DamageAmount | VarValue$ N
SVar:N:ReplaceCount$DamageAmount/Twice
Oracle:Double any damage to enchanted player before it is dealt to that player.";
const LEAK: &str = "Name:Test Coal Toll\nManaCost:0\nTypes:Instant\nA:SP$ LoseLife | ValidTgts$ Player | LifeAmount$ 3\nOracle:Text.";
fn aura(player: PlayerId) -> (Script, ObjectId) {
    let steal = TAKE.replace("ValidTgts$ Creature", "ValidTgts$ Enchantment");
    let bounce = RECALL.replace("ValidTgts$ Creature", "ValidTgts$ Enchantment");
    let life = SPARK
        .replace("Types:Instant", "Types:Instant\nK:Lifelink")
        .replace("Crimson Spark", "Crimson Light");
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(
            &[COAL, SPARK, GUARD, CUB, LEAK, &steal, &bounce, &life],
            &[],
        ),
        2625,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 6);
    }
    sc.cards(
        A,
        Hand,
        &[
            "Test Coal Seal",
            "Test Crimson Guard",
            "Test Crimson Return",
            "Test Coal Toll",
            "Test Crimson Light",
        ],
    );
    sc.cards(A, Hand, &["Test Crimson Spark"; 5]);
    sc.card(B, Battlefield, "Test Crimson Cub");
    sc.card(C, Hand, "Test Crimson Theft");
    let mut s = Script::new(sc.build());
    s.cast("Test Coal Seal").target_player(player).pass_all();
    let id = s.find(A, Battlefield, "Test Coal Seal").unwrap();
    let text = rules_text(s.st.card_def(id)).join(" ").to_lowercase();
    assert!(
        text.contains("enchanted player")
            && text.contains("double")
            && text.contains("to that player"),
        "{text}"
    );
    (s, id)
}
#[test]
fn scaling_survives_a_control_change_but_never_applies_to_life_loss_or_permanents() {
    let (mut s, id) = aura(B);
    s.pass()
        .pass()
        .cast("Test Crimson Theft")
        .target_object(id)
        .pass_all();
    assert_eq!(engine_core::layers::controller_of(&s.st, id), C);
    s.cast("Test Crimson Light").target_player(B).pass_all();
    assert_eq!((s.st.player(A).life, s.st.player(B).life), (44, 36));
    s.cast("Test Coal Toll").target_player(B).pass_all();
    assert_eq!(s.st.player(B).life, 33);
    let cub = s.find(B, Battlefield, "Test Crimson Cub").unwrap();
    s.cast("Test Crimson Spark").target_object(cub).pass_all();
    assert_eq!(s.st.object(cub).damage_marked, 2);
    hit(&mut s, C);
    assert_eq!(s.st.player(C).life, 38);
    s.cast("Test Crimson Spark").target_player(B);
    s.cast("Test Crimson Return")
        .target_object(id)
        .pass_all()
        .pass_all();
    assert_eq!(s.st.player(B).life, 31);
    s.cast("Test Coal Seal").target_player(C).pass_all();
    hit(&mut s, B);
    hit(&mut s, C);
    assert_eq!((s.st.player(B).life, s.st.player(C).life), (29, 34));
}
#[test]
fn the_enchanted_player_orders_the_replacements_including_self_damage() {
    for player in [A, B] {
        let (mut s, id) = aura(player);
        s.cast("Test Crimson Guard")
            .target_player(player)
            .pass_all();
        hit(&mut s, player);
        assert_eq!((s.kind(), s.who()), (ChoiceKind::ChooseReplacement, player));
        for first in [true, false] {
            let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
            saved.pick("order", |_, o| {
                matches!(o,OptionDesc::Replacement{source,..} if *source==id) == first
            });
            assert_eq!(saved.st.player(player).life, if first { 37 } else { 38 });
        }
    }
}
#[test]
fn damage_to_an_enchanted_player_requires_a_player_aura() {
    assert!(forge_test_blockers(COAL).is_empty());
    for bad in [
        COAL.replace("Enchant:Player", "Enchant:Creature"),
        COAL.replace("Player.EnchantedBy", "Player.EnchantedBy+Opponent"),
        COAL.replace("ActiveZones$ Battlefield", "ActiveZones$ Graveyard"),
        COAL.replace("DamageAmount/Twice", "DamageAmount/Unknown"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
