//! D-358. CR 303.4, 603.7 and 702.5. See docs/rules-notes/d358-reanimation-auras.md.
use card_model::TargetFilter;
use engine_core::{
    Event, GameConfig, ObjectId, OptionDesc, PlayerId, attach, layers::chars, testing::Scenario,
    turn::Step, view::player_view, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Echo Cord";
const AURA:&str="Name:Test Echo Cord
ManaCost:0
Types:Enchantment Aura
K:Enchant:Creature.inZoneGraveyard:creature card in a graveyard
T:Mode$ ChangesZone | Origin$ Any | ValidCard$ Card.Self | Destination$ Battlefield | IsPresent$ Card.StrictlySelf | Execute$ Lift | TriggerDescription$ Text.
SVar:Lift:DB$ ChangeZone | Defined$ Enchanted | Origin$ Graveyard | GainControl$ True | Destination$ Battlefield | RememberChanged$ True | SubAbility$ Link
SVar:Link:DB$ Animate | Duration$ Permanent | Defined$ Self | RemoveKeywords$ Enchant:Creature.inZoneGraveyard:creature card in a graveyard | Keywords$ Enchant:Creature.IsRemembered:chosen creature | SubAbility$ Fasten
SVar:Fasten:DB$ Attach | Defined$ Remembered | SubAbility$ Later
SVar:Later:DB$ DelayedTrigger | Mode$ ChangesZone | Origin$ Battlefield | ValidCard$ Card.Self | RememberObjects$ RememberedLKI | Execute$ Release
SVar:Release:DB$ SacrificeAll | Defined$ DelayTriggerRememberedLKI
T:Mode$ ChangesZone | ValidCard$ Card.Self | Origin$ Battlefield | Destination$ Any | Static$ True | Execute$ Forget
SVar:Forget:DB$ Cleanup | ClearRemembered$ True
S:Mode$ Continuous | AffectedDefined$ Enchanted | Affected$ Creature | AddPower$ 2 | Description$ Text.
Oracle:Return enchanted creature card to the battlefield under your control.";
const BODY: &str = "Name:Test Hollow Wren\nManaCost:0\nTypes:Creature Bird\nPT:2/3\nOracle:";
const RETURN: &str = "Name:Test Gust\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Enchantment | Origin$ Battlefield | Destination$ Hand | SpellDescription$ Text.\nOracle:Text.";
const STOP: &str = "Name:Test Stillness\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Activated,Triggered | ValidTgts$ Card,Emblem | SpellDescription$ Text.\nOracle:Text.";
const HUSH: &str = "Name:Test Hush\nManaCost:0\nTypes:Instant\nA:SP$ Animate | ValidTgts$ Permanent | RemoveAllAbilities$ True | SpellDescription$ Text.\nOracle:Text.";
const TAKE: &str = "Name:Test Claim\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const WREN: &str = "Test Hollow Wren";

fn scene(extra: &[&str]) -> Scenario {
    let mut cards = vec![AURA, BODY, RETURN, STOP, HUSH, TAKE];
    cards.extend_from_slice(extra);
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&cards, &[]),
        358,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}

fn enter(hand: &[&str]) -> (Script, ObjectId, ObjectId) {
    let mut sc = scene(&[]);
    sc.card(A, Hand, NAME);
    sc.cards(A, Hand, hand);
    sc.card(B, Hand, "Test Claim");
    let id = sc.card(B, Graveyard, WREN);
    let mut s = Script::new(sc.build());
    s.cast(NAME).target_object(id).pay().pass_all();
    let aura = s.find(A, Battlefield, NAME).unwrap();
    (s, aura, id)
}

fn counter(s: &mut Script) {
    let top = s.st.stack.last().unwrap().id;
    s.cast("Test Stillness").target_object(top).pay().pass_all();
}

#[test]
fn cr_303_4a_cast_and_change_enchant_keep_the_same_source() {
    let (mut s, aura, card) = enter(&[]);
    assert_eq!(s.st.object(aura).attached_to, Some(card));
    assert_eq!(
        attach::enchant(&s.st, aura),
        [TargetFilter::graveyard_creature()]
    );
    assert_eq!(chars(&s.st, card).power, Some(2));
    assert!(s.st.delayed.is_empty());
    let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut copy] {
        game.pass_all();
        let id = game.find(B, Battlefield, WREN).unwrap();
        assert_ne!(card, id);
        assert_eq!(chars(&game.st, id).controller, A);
        assert_eq!(chars(&game.st, id).power, Some(4));
        assert_eq!(
            attach::enchant(&game.st, aura),
            [TargetFilter::ReanimatedCreature]
        );
        assert!(attach::may_attach(&game.st, aura, id));
        for p in [A, B] {
            let v = player_view(&game.st, p);
            assert_eq!(
                v.battlefield
                    .iter()
                    .find(|o| o.id == aura)
                    .unwrap()
                    .attached_to,
                Some(id)
            );
            assert_eq!(v.delayed[0].source, Some(aura));
            assert_eq!(v.delayed[0].objects, [id]);
        }
    }
    assert_eq!(s.st.state_hash(), copy.st.state_hash());
}

#[test]
fn cr_603_4_intervening_if_requires_the_same_source() {
    let (mut s, aura, card) = enter(&["Test Gust"]);
    s.cast("Test Gust")
        .target_object(aura)
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(s.find(B, Graveyard, WREN), Some(card));
    assert!(s.st.delayed.is_empty());
    assert!(s.find(A, Hand, NAME).is_some());
}

#[test]
fn cr_603_7_departure_is_independent_of_the_source_and_current_controller_sacrifices() {
    for spell in ["Test Hush", "Test Gust"] {
        let (mut s, aura, _) = enter(&[spell]);
        s.pass_all();
        let body = s.find(B, Battlefield, WREN).unwrap();
        s.cast(spell).target_object(aura).pay().pass_all();
        assert_eq!(s.st.stack.len(), 1);
        assert!(s.st.delayed.is_empty());
        assert_eq!(chars(&s.st, body).power, Some(2));
        s.pass()
            .cast("Test Claim")
            .target_object(body)
            .pay()
            .pass_all();
        assert_eq!(chars(&s.st, body).controller, B);
        s.pass_all();
        assert_eq!(
            s.count(|e| matches!(e,Event::Sacrificed{player,..} if *player==B)),
            1
        );
        assert!(s.find(B, Graveyard, WREN).is_some());
    }
}

#[test]
fn cr_603_7b_both_triggers_can_be_countered() {
    let (mut s, aura, card) = enter(&["Test Stillness"]);
    counter(&mut s);
    assert_eq!(s.st.object(aura).attached_to, Some(card));
    assert!(s.st.delayed.is_empty());
    let (mut s, aura, _) = enter(&["Test Stillness", "Test Gust"]);
    s.pass_all()
        .cast("Test Gust")
        .target_object(aura)
        .pay()
        .pass_all();
    counter(&mut s);
    assert!(s.find(B, Battlefield, WREN).is_some());
    assert!(s.st.delayed.is_empty());
}

#[test]
fn cr_702_16c_graveyard_protection_is_inactive_but_the_returned_creature_is_protected() {
    for protection in [false, true] {
        let body = if protection {
            "Protection:Enchantment:enchantments"
        } else {
            "Shroud"
        };
        let card = format!(
            "Name:Test Secret Gull\nManaCost:0\nTypes:Creature Bird\nPT:2/2\nK:{body}\nOracle:Text."
        );
        let mut sc = scene(&[&card]);
        let id = sc.card(A, Graveyard, "Test Secret Gull");
        sc.card(A, Hand, NAME);
        let mut s = Script::new(sc.build());
        s.cast(NAME).target_object(id).pay().pass_all().pass_all();
        assert_eq!(s.find(A, Graveyard, NAME).is_some(), protection);
        assert!(s.find(A, Battlefield, "Test Secret Gull").is_some());
        if protection {
            s.pass_all();
            assert!(s.find(A, Graveyard, "Test Secret Gull").is_some());
        }
    }
}

#[test]
fn incomplete_or_ambiguous_links_do_not_compile() {
    assert!(forge_test_blockers(AURA).is_empty());
    for (old, new) in [
        ("Card.StrictlySelf", "Card.Self"),
        ("Creature.IsRemembered", "Creature"),
        ("chosen creature", "chosen creature & Haste"),
        ("GainControl$ True", "GainControl$ False"),
        ("Duration$ Permanent", "Duration$ UntilEndOfTurn"),
        ("DelayTriggerRememberedLKI", "Self"),
        (
            "Defined$ Remembered",
            "Defined$ Remembered | Optional$ True",
        ),
        ("ClearRemembered$ True", "ClearRemembered$ False"),
    ] {
        assert!(
            !forge_test_blockers(&AURA.replace(old, new)).is_empty(),
            "{old}"
        );
    }
}

#[test]
fn cr_608_3b_illegal_before_resolution_or_while_enter_trigger_waits() {
    let exile = "Name:Test Rake\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
    for entered in [false, true] {
        let mut sc = scene(&[exile]);
        let own = sc.card(A, Graveyard, WREN);
        let other = sc.card(B, Graveyard, WREN);
        sc.card(B, Battlefield, WREN);
        sc.card(A, Graveyard, "Forest");
        sc.cards(A, Hand, &[NAME, "Test Rake"]);
        let mut s = Script::new(sc.build());
        s.cast(NAME);
        assert_eq!(s.options().len(), 2);
        let id = if entered { own } else { other };
        s.target_object(id).pay();
        if entered {
            s.pass_all();
        }
        s.cast("Test Rake")
            .target_object(id)
            .pay()
            .pass_all()
            .pass_all();
        assert!(s.find(A, Graveyard, NAME).is_some());
        assert!(s.st.delayed.is_empty());
        assert_eq!(s.st.zones.battlefield.len(), 1);
    }
}

#[test]
fn cr_400_7_link_does_not_follow_a_second_zone_change() {
    let blink = "Name:Test Fade\nManaCost:0\nTypes:Instant
A:SP$ ChangeZone | ValidTgts$ Creature | Origin$ Battlefield | Destination$ Exile | RememberChanged$ True | SubAbility$ Back | SpellDescription$ Text.
SVar:Back:DB$ ChangeZone | Origin$ Exile | Destination$ Battlefield | Defined$ Remembered | SubAbility$ End
SVar:End:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";
    let mut sc = scene(&[blink]);
    let other = sc.card(A, Battlefield, WREN);
    let id = sc.card(B, Graveyard, WREN);
    sc.cards(A, Hand, &[NAME, "Test Fade"]);
    let mut s = Script::new(sc.build());
    s.cast(NAME).target_object(id).pay().pass_all().pass_all();
    let aura = s.find(A, Battlefield, NAME).unwrap();
    assert!(!attach::may_attach(&s.st, aura, other));
    let body = s.find(B, Battlefield, WREN).unwrap();
    s.cast("Test Fade").target_object(body).pay().pass_all();
    assert!(s.find(A, Graveyard, NAME).is_some());
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_ne!(s.find(B, Battlefield, WREN).unwrap(), body);
    assert_eq!(s.count(|e| matches!(e, Event::Sacrificed { .. })), 0);
}

fn targeted() -> String {
    AURA.replace("Types:Enchantment Aura\nK:Enchant:Creature.inZoneGraveyard:creature card in a graveyard","Types:Enchantment")
        .replacen("Defined$ Enchanted","ValidTgts$ Creature | ChangeNum$ 1",1)
        .replace("Defined$ Self | RemoveKeywords$ Enchant:Creature.inZoneGraveyard:creature card in a graveyard","Types$ Aura")
        .replace("S:Mode$ Continuous | AffectedDefined$ Enchanted | Affected$ Creature | AddPower$ 2 | Description$ Text.\n","")
}

#[test]
fn cr_613_1d_targeted_trigger_makes_a_normal_enchantment_an_aura() {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[&targeted(), BODY, RETURN], &[]),
        358,
    );
    sc.turn(A, Step::PrecombatMain);
    let id = sc.card(B, Graveyard, WREN);
    sc.cards(A, Hand, &[NAME, "Test Gust"]);
    let mut s = Script::new(sc.build());
    s.cast(NAME).pay().pass_all();
    let aura = s.find(A, Battlefield, NAME).unwrap();
    assert!(!chars(&s.st, aura).has_subtype("Aura"));
    s.target_object(id).pass_all();
    assert!(chars(&s.st, aura).has_subtype("Aura"));
    let body = s.find(B, Battlefield, WREN).unwrap();
    assert_eq!(s.st.object(aura).attached_to, Some(body));
    s.cast("Test Gust")
        .target_object(aura)
        .pay()
        .pass_all()
        .pass_all();
    assert!(s.find(B, Graveyard, WREN).is_some());
}

#[test]
fn cr_303_4f_g_noncast_chooses_any_graveyard_or_stays_put() {
    let recall = "Name:Test Repair\nManaCost:0\nTypes:Sorcery\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | ValidTgts$ Enchantment.YouCtrl | SpellDescription$ Text.\nOracle:Text.";
    for legal in [false, true] {
        let mut sc = scene(&[recall]);
        let aura = sc.card(A, Graveyard, NAME);
        sc.card(A, Battlefield, WREN);
        sc.card(A, Hand, "Test Repair");
        let pick = if legal {
            sc.card(A, Graveyard, WREN);
            Some(sc.card(B, Graveyard, WREN))
        } else {
            None
        };
        let mut s = Script::new(sc.build());
        s.cast("Test Repair").target_object(aura).pay().pass_all();
        if let Some(card) = pick {
            assert_eq!(s.options().len(), 2);
            s.pick(
                "other graveyard",
                |_, o| matches!(o,OptionDesc::Card{card:c} if *c==card),
            );
            let id = s.find(A, Battlefield, NAME).unwrap();
            assert_eq!(s.st.object(id).attached_to, Some(card));
            s.pass_all();
            assert!(s.find(B, Battlefield, WREN).is_some());
        } else {
            assert_eq!(s.find(A, Graveyard, NAME), Some(aura));
        }
    }
}

#[test]
fn cr_603_7_the_link_survives_save_and_can_be_countered_after_departure() {
    let (mut s, aura, _) = enter(&["Test Gust", "Test Stillness"]);
    s.pass_all();
    let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut restored] {
        game.cast("Test Gust").target_object(aura).pay().pass_all();
        assert_eq!(game.st.stack.len(), 1);
        counter(game);
        assert!(game.find(B, Battlefield, WREN).is_some());
    }
    assert_eq!(s.st.state_hash(), restored.st.state_hash());
}

#[test]
fn cr_514_3a_sacrificing_the_aura_at_cleanup_triggers_the_linked_sacrifice() {
    let instant = targeted().replace("Types:Enchantment", "Types:Enchantment\nK:MayFlashSac");
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[&instant, BODY], &[]),
        359,
    );
    sc.turn(A, Step::End);
    sc.card(A, Hand, NAME);
    let card = sc.card(B, Graveyard, WREN);
    let mut s = Script::new(sc.build());
    s.cast(NAME).pay().pass_all().target_object(card).pass_all();
    assert_eq!(s.st.delayed.len(), 2);
    let body = s.find(B, Battlefield, WREN).unwrap();
    s.pass_all();
    assert_eq!(s.st.turn.step, Step::Cleanup);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert!(s.find(A, Graveyard, NAME).is_some());
    assert_eq!(s.find(B, Battlefield, WREN), Some(body));
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert!(s.find(B, Graveyard, WREN).is_some());
    assert_eq!(s.count(|e| matches!(e, Event::Sacrificed { .. })), 2);
}

#[test]
fn cr_503_1_tapped_return_upkeep_payment_then_departure() {
    let dance=AURA.replace("RememberChanged$ True","RememberChanged$ True | Tapped$ True")
        .replace("DelayTriggerRememberedLKI","DirectRemembered")
        .replace("Oracle:Return","R:Event$ Untap | ValidCard$ Creature.EnchantedBy | ValidStepTurnToController$ You | Layer$ CantHappen | Secondary$ True | Description$ Text.
T:Mode$ Phase | Phase$ Upkeep | ValidPlayer$ Player.EnchantedController | TriggerZones$ Battlefield | OptionalDecider$ EnchantedController | Execute$ Wake | TriggerDescription$ Text.
SVar:Wake:AB$ Untap | Defined$ Enchanted | Cost$ 1 B\nOracle:Return");
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[&dance, BODY, TAKE, RETURN], &[]),
        390,
    );
    sc.turn(A, Step::PostcombatMain);
    sc.cards(A, Hand, &[NAME, "Test Gust"]);
    sc.cards(B, Battlefield, &["Swamp"; 2]);
    sc.card(B, Hand, "Test Claim");
    let card = sc.card(B, Graveyard, WREN);
    let mut s = Script::new(sc.build());
    s.cast(NAME).target_object(card).pay().pass_all().pass_all();
    let aura = s.find(A, Battlefield, NAME).unwrap();
    let creature = s.find(B, Battlefield, WREN).unwrap();
    assert!(s.st.object(creature).tapped);
    s.pass()
        .cast("Test Claim")
        .target_object(creature)
        .pay()
        .pass_all()
        .pass_all()
        .pass_all();
    assert_eq!(s.st.turn.step, Step::Upkeep);
    assert!(s.st.object(creature).tapped);
    s.pass_all();
    assert_eq!(s.who(), B);
    s.pick("pay", |_, o| {
        matches!(o, OptionDesc::Accept | OptionDesc::PayCost { .. })
    })
    .pay();
    assert!(!s.st.object(creature).tapped);
    s.pass()
        .cast("Test Gust")
        .target_object(aura)
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(
        s.count(|e| matches!(e,Event::Sacrificed{player,..} if *player==B)),
        1
    );
}
