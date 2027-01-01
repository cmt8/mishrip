//! D-1777. Temporary permissions test each proposed spell face.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const SIGNAL: &str = "Name:Test Troop Signal\nManaCost:1\nTypes:Enchantment\n\
T:Mode$ Attacks | ValidCard$ Creature.equipped+YouCtrl | TriggerZones$ Battlefield | Execute$ Take | TriggerDescription$ Text.\n\
SVar:Take:DB$ Dig | DigNum$ 1 | Defined$ You | ChangeNum$ All | DestinationZone$ Exile | RememberChanged$ True | SubAbility$ Offer\n\
SVar:Offer:DB$ Effect | RememberObjects$ Remembered | StaticAbilities$ Play,Discount | ForgetOnMoved$ Exile | SubAbility$ Clear\n\
SVar:Play:Mode$ Continuous | AffectedZone$ Exile | MayPlay$ True | Affected$ Card.IsRemembered\n\
SVar:Discount:Mode$ Continuous | AffectedZone$ Exile | Affected$ Equipment.IsRemembered | ValidAfterStack$ Spell.Equipment | MayPlay$ True | MayPlayWithoutManaCost$ True\n\
SVar:Clear:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";
const MAGIC: &str = "Test Slanted Sky";
const SKY: &str = "Name:Test Slanted Sky\nManaCost:0\nTypes:Sorcery\n\
A:SP$ DigUntil | Defined$ Opponent | Valid$ Card | FoundDestination$ Exile | RevealedDestination$ Exile | MinTotalCMC$ 3 | RememberRevealed$ True | SubAbility$ Free | SpellDescription$ Text.\n\
SVar:Free:DB$ Effect | StaticAbilities$ Call | ForgetOnMoved$ Exile | RememberObjects$ Remembered | SubAbility$ End\n\
SVar:Call:Mode$ Continuous | MayPlay$ True | MayPlayWithoutManaCost$ True | Affected$ Card.IsRemembered+nonLand | AffectedZone$ Exile\n\
SVar:End:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";
const RAM: &str = "Name:Test Storm Sheep\nManaCost:1\nTypes:Creature Sheep\nPT:1/2\nOracle:";
const BLADE: &str =
    "Name:Test Storm Dagger\nManaCost:1\nTypes:Artifact Equipment\nK:Equip:1\nOracle:Text.";
const MODAL: &str = "Name:Test Bright Star\nManaCost:1\nTypes:Artifact\nAlternateMode:Modal\nOracle:\n\nALTERNATE\n\nName:Test Bright Cap\nManaCost:5\nTypes:Artifact Equipment\nK:Equip:2\nOracle:Text.";
const FOG: &str = "Name:Test Lost Story\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Enchantment | SpellDescription$ Text.\nOracle:Text.";
const BIG: &str = "Name:Test Tall Tower\nManaCost:4\nTypes:Artifact\nOracle:";
const FLASH: &str =
    "Name:Test Warm Light\nManaCost:3\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 5\nOracle:Text.";
fn scene(players: u8) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(players),
        forge_test_catalog(&[SIGNAL, SKY, RAM, BLADE, MODAL, FOG, BIG, FLASH], &[]),
        1777,
    );
    sc.turn(A, Step::PrecombatMain);
    for i in 0..players {
        sc.library(PlayerId(i), "Island", 6);
    }
    sc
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
    panic!("missed phase");
}
fn attack(top: &str, land_played: bool) -> Script {
    let mut sc = scene(2);
    sc.turn(A, Step::BeginningOfCombat);
    sc.st.players[0].lands_played_this_turn = land_played as u32;
    let card = sc.card(A, Battlefield, "Test Troop Signal");
    let ram = sc.card(A, Battlefield, "Test Storm Sheep");
    for _ in 0..2 {
        let gear = sc.card(A, Battlefield, "Test Storm Dagger");
        sc.attach(gear, ram);
    }
    sc.card(A, Battlefield, "Forest");
    sc.card(A, Library, top);
    sc.card(A, Hand, "Test Lost Story");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(card)).join(" ");
    assert!(
        text.contains("play")
            && text.contains("Equipment spells")
            && text.contains("without paying their mana costs"),
        "{text}"
    );
    s.pass_all().pick("attack", |_, o| {
        matches!(o, OptionDesc::Attack { defender: B, .. })
    });
    assert_eq!(s.st.stack.len(), 1);
    s.cast("Test Lost Story")
        .target("Test Troop Signal")
        .pass_all()
        .pass_all();
    assert!(s.find(A, Graveyard, "Test Troop Signal").is_some());
    assert_eq!(s.st.zones.exile.len(), 1);
    assert!(!s.can_cast_with(top) && !s.can_cast(top));
    until(&mut s, A, Step::PostcombatMain);
    s
}
#[test]
fn another_price_does_not_replace_the_normal_one() {
    for free in [true, false] {
        let name = "Test Storm Dagger";
        let mut s = attack(name, false);
        assert!(s.can_cast(name) && s.can_cast_with(name));
        let land = s.find(A, Battlefield, "Forest").unwrap();
        s.st = load_json(&save_json(&s.st)).unwrap();
        if free {
            s.cast_with(name);
        } else {
            s.cast(name).pay();
        }
        assert_ne!(s.st.object(land).tapped, free);
        s.pass_all();
        assert!(s.st.zones.exile.is_empty());
    }
}
#[test]
fn cr_601_3e_only_matching_spell_faces_are_free() {
    let mut s = attack("Test Bright Star", false);
    assert!(s.can_cast("Test Bright Star") && !s.can_cast_with("Test Bright Star"));
    assert!(s.can_cast_with("Test Bright Cap"));
    s.cast_with("Test Bright Cap").pass_all();
    assert!(s.find(A, Battlefield, "Test Bright Cap").is_some());
    let s = attack("Test Storm Sheep", false);
    assert!(s.can_cast("Test Storm Sheep") && !s.can_cast_with("Test Storm Sheep"));
}
#[test]
fn ordinary_permission_does_not_grant_an_extra_land_play() {
    for played in [true, false] {
        let s = attack("Mountain", played);
        let land = s.find(A, Exile, "Mountain").unwrap();
        assert_ne!(
            s.options().contains(&OptionDesc::PlayLand { card: land }),
            played
        );
    }
}
#[test]
fn cr_608_2f_all_rounds_finish_before_granting_the_temporary_price() {
    let mut sc = scene(3);
    sc.card(A, Hand, MAGIC);
    sc.cards(
        B,
        Library,
        &["Test Tall Tower", "Test Storm Sheep", "Forest"],
    );
    sc.card(C, Library, "Test Warm Light");
    let old = sc.card(B, Exile, "Test Warm Light");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, MAGIC).unwrap())).join(" ");
    assert!(
        text.contains("total mana value 3") && text.contains("without paying"),
        "{text}"
    );
    s.cast(MAGIC).pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(s.st.zones.exile.len(), 5);
    assert!(
        s.can_cast_with("Test Tall Tower")
            && s.can_cast_with("Test Storm Sheep")
            && s.can_cast_with("Test Warm Light")
    );
    assert!(!s.has(
        |_, o| matches!(o,OptionDesc::CastWith{card,..} if *card==old)
            || matches!(o, OptionDesc::PlayLand { .. })
    ));
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.cast_with("Test Tall Tower").pass_all();
    let tower = s.find(B, Battlefield, "Test Tall Tower").unwrap();
    assert_eq!(engine_core::layers::chars(&s.st, tower).controller, A);
    assert!(s.can_cast_with("Test Warm Light"));
    until(&mut s, B, Step::Upkeep);
    s.pass().pass();
    assert_eq!(s.who(), A);
    assert!(!s.can_cast_with("Test Warm Light"));
}
#[test]
fn mismatched_subtypes_and_different_exile_grants_are_rejected() {
    for bad in [
        SIGNAL.replace("Spell.Equipment", "Spell.Vehicle"),
        SIGNAL.replace("Equipment.IsRemembered", "Equipment.YouOwn"),
        SKY.replace("MinTotalCMC$ 3", "MinTotalCMC$ 0"),
        SKY.replace("Card.IsRemembered+nonLand", "Card.IsRemembered"),
        SKY.replace("ClearRemembered$ True", "ClearRemembered$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-2743. See docs/rules-notes/d2743-exile-reduction.md.
mod attack_discount {
    use super::*;
    use engine_core::ObjectId;
    const GUIDE: &str = "Name:Test Trail Guide\nManaCost:2\nTypes:Creature Human\nPT:1/4\n\
    T:Mode$ AttackersDeclared | AttackingPlayer$ You | Execute$ Scout | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
    SVar:Scout:DB$ Dig | DigNum$ N | ChangeNum$ All | DestinationZone$ Exile | RememberChanged$ True | SubAbility$ Grant\n\
    SVar:Grant:DB$ Effect | StaticAbilities$ Reduce,Permit | RememberObjects$ Remembered | SetChosenNumber$ N | SubAbility$ Wipe\n\
    SVar:Reduce:Mode$ ReduceCost | ValidCard$ Card.wasCastFromExile | Type$ Spell | Activator$ You | Amount$ Count$ChosenNumber | Description$ Text.\n\
    SVar:Permit:Mode$ Continuous | Affected$ Card.IsRemembered+nonLand | AffectedZone$ Exile | MayPlay$ True | Description$ Text.\n\
    SVar:Wipe:DB$ Cleanup | ClearRemembered$ True\nSVar:N:TriggeredPlayersAttackedTarget$Amount\nOracle:Reduce costs based on the number of players being attacked.";
    const MAP: &str = "Name:Test Old Map\nManaCost:0\nTypes:Sorcery\n\
    A:SP$ Dig | Defined$ You | DigNum$ 1 | ChangeNum$ All | DestinationZone$ Exile | RememberChanged$ True | SubAbility$ Grant | SpellDescription$ Text.\n\
    SVar:Grant:DB$ Effect | StaticAbilities$ Play | RememberObjects$ Remembered | ForgetOnMoved$ Exile | SubAbility$ Wipe\n\
    SVar:Wipe:DB$ Cleanup | ClearRemembered$ True\n\
    SVar:Play:Mode$ Continuous | Affected$ Card.IsRemembered | AffectedZone$ Exile | MayPlay$ True | Description$ Text.\nOracle:Text.";
    const LENS: &str = "Name:Test Trail Lens\nManaCost:0\nTypes:Artifact\nA:AB$ CopySpellAbility | Cost$ T | TargetType$ Triggered | ValidTgts$ Card,Emblem | SpellDescription$ Text.\nOracle:Text.";
    const END: &str = "Name:Test Fall\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature\nOracle:Text.";
    const HERO: &str = "Name:Test Trail Hero\nManaCost:2\nTypes:Legendary Planeswalker Ajani\nLoyalty:4\nA:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
    const WARM: &str = "Test Warm Light";
    const SHEEP: &str = "Test Storm Sheep";
    fn scene(top: &[&str]) -> Scenario {
        let mut sc = Scenario::new(
            GameConfig::commander(3),
            forge_test_catalog(&[GUIDE, RAM, FLASH, END, MAP, HERO, LENS], &[]),
            2743,
        );
        sc.turn(A, Step::PrecombatMain);
        for p in [B, C] {
            sc.library(p, "Swamp", 6);
        }
        sc.cards(A, Library, top);
        sc.cards(A, Battlefield, &["Test Trail Guide", "Forest"]);
        sc.cards(A, Hand, &["Test Old Map", WARM, "Test Fall", "Test Fall"]);
        sc
    }
    fn attack(sc: Scenario, attackers: &[(ObjectId, PlayerId)]) -> Script {
        let mut s = Script::new(sc.build());
        s.cast("Test Old Map").pass_all();
        assert!(!s.can_cast(WARM));
        s.pass_all().pass_all();
        s.respond(Response::Pick(vec![])); // The guide stays home.
        for &(attacker, defender) in attackers {
            s.pick("attack", |_, o| {
                *o == OptionDesc::Attack { attacker, defender }
            });
        }
        assert_eq!(s.st.stack.len(), 1);
        s
    }
    #[test]
    fn distinct_players_set_a_discount_that_survives_combat_and_applies_to_earlier_permissions() {
        let mut sc = scene(&["Plains", SHEEP, "Island", WARM]);
        let birds = sc.cards(A, Battlefield, &[SHEEP; 3]);
        let mut s = attack(sc, &[(birds[0], B), (birds[1], B), (birds[2], C)]);
        let discounted = s.st.zones.exile[0];
        s.cast("Test Fall")
            .target("Test Trail Guide")
            .pass_all()
            .pass_all();
        assert_eq!(s.st.zones.exile.len(), 3);
        let land = s.st.zones.exile[1];
        let sheep = s.st.zones.exile[2];
        assert!(!s.can_cast(SHEEP));
        until(&mut s, A, Step::PostcombatMain);
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            assert!(!g.options().contains(&OptionDesc::PlayLand { card: land }));
            assert!(!g.options().contains(&OptionDesc::CastSpell {
                card: g.find(A, Hand, WARM).unwrap()
            }));
            g.pick("free sheep", |_, o| {
                *o == OptionDesc::CastSpell { card: sheep }
            })
            .pay()
            .pass_all();
            g.pick("discounted earlier card", |_, o| {
                *o == OptionDesc::CastSpell { card: discounted }
            })
            .pay()
            .pass_all();
            assert_eq!(g.st.player(A).life, 45);
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
    #[test]
    fn a_removed_attacker_changes_the_number_before_resolution_only() {
        for before in [true, false] {
            let mut sc = scene(&["Plains", "Island", WARM]);
            let birds = sc.cards(A, Battlefield, &[SHEEP; 2]);
            let mut s = attack(sc, &[(birds[0], B), (birds[1], C)]);
            if !before {
                s.pass_all();
            }
            s.cast("Test Fall").target_object(birds[1]).pass_all();
            if before {
                s.pass_all();
            }
            assert_eq!(s.st.zones.exile.len(), if before { 2 } else { 3 });
            assert_eq!(s.can_cast(WARM), !before);
            until(&mut s, B, Step::Upkeep);
            s.pass().pass();
            assert_eq!(s.who(), A);
            assert!(!s.can_cast(WARM));
        }
    }
    #[test]
    fn an_empty_library_does_not_erase_discount_and_copied_reductions_add() {
        let mut sc = scene(&[WARM]);
        let bird = sc.card(A, Battlefield, SHEEP);
        sc.card(A, Battlefield, "Test Trail Lens");
        let mut s = attack(sc, &[(bird, B)]);
        let trigger = s.st.stack[0].id;
        s.activate("Test Trail Lens")
            .target_object(trigger)
            .pay()
            .pass_all()
            .pass_all();
        assert!(!s.can_cast(WARM));
        s.pass_all();
        assert_eq!(s.st.zones.exile.len(), 1);
        s.cast(WARM).pay().pass_all();
        assert_eq!(s.st.player(A).life, 45);
    }
    #[test]
    fn a_planeswalker_alone_triggers_the_ability_but_does_not_count_as_a_player() {
        let mut sc = scene(&[WARM]);
        let attacker = sc.card(A, Battlefield, SHEEP);
        let planeswalker = sc.card(B, Battlefield, "Test Trail Hero");
        sc.counters(planeswalker, card_model::CounterKind::LOYALTY, 4);
        let mut s = Script::new(sc.build());
        s.pass_all()
            .pass_all()
            .respond(Response::Pick(vec![]))
            .pick("walker", |_, o| {
                *o == OptionDesc::AttackPlaneswalker {
                    attacker,
                    planeswalker,
                }
            });
        assert_eq!(s.st.stack.len(), 1);
        s.pass_all();
        assert!(s.st.zones.exile.is_empty());
    }
    #[test]
    fn reject_unlinked_prices_different_origins_or_changed_counts() {
        for bad in [
            GUIDE.replace("SetChosenNumber$ N", "SetChosenNumber$ 3"),
            GUIDE.replace("AttackingPlayer$ You", "AttackingPlayer$ Player"),
            GUIDE.replace("Card.wasCastFromExile", "Card.wasCastFromGraveyard"),
            GUIDE.replace("IsRemembered+nonLand", "IsRemembered"),
            GUIDE.replace("number of players being attacked", "number of permanents"),
            GUIDE.replace("ClearRemembered$ True", "ClearRemembered$ False"),
        ] {
            assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
        }
    }
}
