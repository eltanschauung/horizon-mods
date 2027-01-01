//! The Kappa Guide as a modpack guide book, after the Java packs' Patchouli books: a two-page
//! spread on the vanilla book's own page art, a contents page of categories, each category's
//! entries, and entries of pages that show the thing itself (a large render of the block or
//! item), its crafting grid as the recipe has it (`guide_recipes.rs`), an infusion, or a picture
//! of the Faith Altar built. Right-clicking the guide opens it on the client (a mod screen of this
//! mod's own); it keeps its place between openings.
//!
//! Clicks: a category or entry opens it, the arrows turn the page, Back (or a right-click,
//! Backspace) goes back. The mouse wheel and the arrow keys turn pages too.

use std::sync::Mutex;

use mod_api::{ClientHost, DrawContext, Identifier, ItemStack, Text};

use crate::guide_recipes::RECIPES;

pub const MOD_ID: &str = "kappa_tech";

/// One page of an entry.
pub enum Page {
    /// Text alone.
    Note(&'static str),
    /// A large picture of an item or block, its name, and text.
    Spot(&'static str, &'static str),
    /// The crafting grid that makes an item, and text.
    Craft(&'static str, &'static str),
    /// A Metallurgic Infuser recipe: input, infuse item, infuse mB, output; and text.
    Infuse(&'static str, &'static str, u32, &'static str, &'static str),
    /// The Faith Altar built, and text.
    Altar(&'static str),
    /// A row of items, and text.
    Row(&'static [&'static str], &'static str),
    /// A button that sends a command (`/` first) as the reader, and text.
    Run(&'static str, &'static str, &'static str),
    /// The Universal Controller's network drawn with its blocks, and text.
    Network(&'static str),
}

pub struct Entry {
    pub name: &'static str,
    pub icon: &'static str,
    pub pages: &'static [Page],
}

pub struct Category {
    pub name: &'static str,
    pub icon: &'static str,
    pub about: &'static str,
    pub entries: &'static [Entry],
}

use Page::*;

macro_rules! k {
    ($id:literal) => {
        concat!("kappa_tech:", $id)
    };
}

pub static BOOK: &[Category] = &[
    Category {
        name: "Getting Started",
        icon: k!("kappa_guide"),
        about: "Nitori's notes: power from fairies, steam, sun and wind, cells to keep it, pipes to move it, and what runs on it.",
        entries: &[
            Entry { name: "Welcome, engineer", icon: k!("kappa_guide"), pages: &[
                Spot(k!("kappa_guide"), "This book: a book and a Kappa Alloy. Right-click to read."),
                Note("Click a category, then an entry. The arrows turn pages; Back, a right-click or Backspace goes back.\n\nThe mouse wheel and the arrow keys turn pages too."),
                Craft(k!("kappa_guide"), "Lost it? Craft another: it keeps no state of its own."),
            ] },
            Entry { name: "Machines", icon: k!("kappa_boiler"), pages: &[
                Note("Right-click a machine with an empty hand for its screen; hover its bars for numbers.\n\nAny tool mines Kappa blocks; a pickaxe is faster."),
                Note("Power is FE, the game's own: other mods' cables and machines reach Kappa's, and Kappa's reach theirs."),
                Row(&[k!("kappa_extractor"), k!("kappa_boiler"), k!("moisture_turbine"), k!("solar_generator"), k!("wind_generator"), k!("metallurgic_infuser")], "The machines in this book. Each has its own entry."),
            ] },
            Entry { name: "The first hour", icon: k!("kappa_alloy"), pages: &[
                Note("Build in this order:\n1. Kappa Alloy\n2. Fairy Jars, Extractor\n3. Boiler, then Turbine\n4. A Kappa Cell\n5. Energy pipes, Wrench\n6. The Infuser"),
                Note("After that: solar and wind for steady power, a Kappa Server for a lot of it, item pipes and the Terminal for your stores, and the Converter for Virtual Experience."),
            ] },
        ],
    },
    Category {
        name: "Materials",
        icon: k!("upgraded_kappa_alloy"),
        about: "The alloys every machine is made of, and the fairy goods the boiler burns.",
        entries: &[
            Entry { name: "Kappa Alloy", icon: k!("kappa_alloy"), pages: &[
                Spot(k!("kappa_alloy"), "The base of everything: an iron ingot and a gold ingot, shapeless."),
                Craft(k!("kappa_alloy"), "Make a stack early: the guide, pipes and the first machines all want it."),
            ] },
            Entry { name: "Upgraded Kappa Alloy", icon: k!("upgraded_kappa_alloy"), pages: &[
                Infuse(k!("kappa_alloy"), "minecraft:diamond", 20, k!("upgraded_kappa_alloy"), "Kappa Alloy with 20 mB of diamond, in a powered Metallurgic Infuser."),
                Note("It makes the Nitori Doll, the Upgraded Kappa Cell, the item pipe, the generators, the Converter and the Server."),
            ] },
            Entry { name: "Giga Kappa Alloy", icon: k!("giga_kappa_alloy"), pages: &[
                Infuse(k!("upgraded_kappa_alloy"), "minecraft:diamond", 80, k!("giga_kappa_alloy"), "Upgraded Kappa Alloy and 80 mB of diamond infuse."),
                Note("It crafts the Giga Kappa Cell, the biggest store of power there is."),
            ] },
            Entry { name: "Fairy goods", icon: k!("fairy_milk"), pages: &[
                Row(&[k!("jar_of_fairy"), k!("fairy_milk"), k!("gensokyo_bloom"), k!("bloom_nectar")], "A Jar of Fairies gives Fairy Milk in the Extractor. A Gensokyo Bloom gives Bloom Nectar."),
                Note("Fairy Milk: 150 FE and 700 mB of steam in a boiler.\n\nBloom Nectar: 6,000 FE, no steam. It pays even when the boiler heats with power.\n\nYuuka and Wakasagi dolls find Blooms at their work."),
            ] },
        ],
    },
    Category {
        name: "Power",
        icon: k!("moisture_turbine"),
        about: "Making FE: fairies boiled into steam, steam turned in a turbine, sun and wind.",
        entries: &[
            Entry { name: "Fairy Jars", icon: k!("fairy_jar"), pages: &[
                Craft(k!("fairy_jar"), "Catches fairies outside Gensokyo: 8 of a kind a jar."),
                Note("Rarer fairies give more milk.\n\nThe jar comes back from the Extractor to milk again, now and then with one fairy fewer."),
                Note("Making friends\n\nUse the jar in the air: each fairy in it takes one Pacifier.\n\nSneak + right-click a block to let one out, then offer her flowers until she likes you."),
                Note("A friend follows you, fights for you, and stays when you click her with an empty hand.\n\nOne who stays within 20 blocks of a Doll Anchor patrols round it.\n\nFairies need no jar: a flower will do."),
            ] },
            Entry { name: "Kappa Extractor", icon: k!("kappa_extractor"), pages: &[
                Spot(k!("kappa_extractor"), "Milks fairies in jars and presses Gensokyo Blooms. Needs no power."),
                Note("Feed it by clicking with the item, through its slot, or by item pipe."),
                Craft(k!("kappa_extractor"), ""),
            ] },
            Entry { name: "Kappa Boiler", icon: k!("kappa_boiler"), pages: &[
                Spot(k!("kappa_boiler"), "Boils Fairy Milk into steam and a little power, Bloom Nectar into a lot. It needs heat."),
                Note("Heat comes from lava, fire charges, furnaces burning on Kappa Gas Pipes (for nothing), or its own power.\n\nA Fairy Jar set on top is milked straight in."),
                Craft(k!("kappa_boiler"), ""),
            ] },
            Entry { name: "Moisture Turbine", icon: k!("moisture_turbine"), pages: &[
                Spot(k!("moisture_turbine"), "Turns a boiler's steam into power, beside it or joined by gas pipes."),
                Note("Each side in water gives a little more, even with no steam at all: 7% more for each other turbine in water joined to it side by side."),
                Craft(k!("moisture_turbine"), ""),
            ] },
            Entry { name: "Solar Generator", icon: k!("solar_generator"), pages: &[
                Spot(k!("solar_generator"), "5 FE a tick in sunlight under open sky; a fifth of that in rain."),
                Craft(k!("solar_generator"), ""),
            ] },
            Entry { name: "Wind Generator", icon: k!("wind_generator"), pages: &[
                Spot(k!("wind_generator"), "4 FE a tick at Y 24, up to 16 at Y 255. Needs 4 open blocks above."),
                Craft(k!("wind_generator"), ""),
            ] },
        ],
    },
    Category {
        name: "Storing Power",
        icon: k!("kappa_cell"),
        about: "Cells to keep FE, the Server rack that joins many of them, and charging items.",
        entries: &[
            Entry { name: "Kappa Cells", icon: k!("kappa_cell"), pages: &[
                Row(&[k!("kappa_cell"), k!("upgraded_kappa_cell"), k!("giga_kappa_cell")], "6.4M, 25.6M and 102.4M FE. A cell keeps its power when broken."),
                Craft(k!("kappa_cell"), ""),
                Craft(k!("upgraded_kappa_cell"), ""),
                Craft(k!("giga_kappa_cell"), ""),
                Row(&[k!("creative_kappa_cell"), k!("infinite_kappa_cell")], "Creative only: the Creative Kappa Cell comes full; the Infinite one never runs out."),
            ] },
            Entry { name: "Charging", icon: k!("doll_charger"), pages: &[
                Note("A generator's, turbine's or Doll Charger's slot charges any item that holds FE, a cell or the Building Gadget too, from that machine's power."),
            ] },
            Entry { name: "Kappa Server", icon: k!("kappa_server"), pages: &[
                Spot(k!("kappa_server"), "A rack for 20 cells, 3 blocks tall: one store, reached by pipes on any side."),
                Note("More cells move more power. Set racks side by side, facing the same way, and they join as one.\n\nEvery 5 racks add 10 more slots, on the fifth.\n\nThe arrows in its screen go from rack to rack."),
                Craft(k!("kappa_server"), ""),
            ] },
            Entry { name: "Kappa Drives", icon: k!("kappa_drive"), pages: &[
                Row(&[k!("kappa_drive"), k!("upgraded_kappa_drive"), k!("giga_kappa_drive")], "2,500, 10,000 and 40,000 items. A drive keeps them when taken out."),
                Note("Drives go on a Kappa Server's shelves, never set down.\n\nThey need racks of their own, not joined to racks of cells. Their rack's top shows red.\n\nThe Terminal reaches them as one store."),
                Craft(k!("kappa_drive"), "Eight cells round a Diamond Chest Upgrade."),
                Craft(k!("upgraded_kappa_drive"), ""),
                Craft(k!("giga_kappa_drive"), ""),
            ] },
        ],
    },
    Category {
        name: "Pipes and Storage",
        icon: k!("kappa_item_pipe"),
        about: "Moving power, items and steam, and keeping your things: chests and the Terminal.",
        entries: &[
            Entry { name: "Pipes", icon: k!("kappa_energy_pipe"), pages: &[
                Row(&[k!("kappa_energy_pipe"), k!("kappa_item_pipe"), k!("kappa_gas_pipe")], "Energy, item and gas pipes join any block they can use."),
                Note("Every end gives at first. Set one to pull with the Wrench, and it feeds every giving end.\n\nEnergy: 6,400 FE a tick.\nItems: 8 each half second.\nGas: furnaces to boilers, boilers to turbines."),
                Craft(k!("kappa_energy_pipe"), ""),
                Craft(k!("kappa_item_pipe"), "The item pipe needs Upgraded Kappa Alloy."),
                Craft(k!("kappa_gas_pipe"), ""),
            ] },
            Entry { name: "Kappa Wrench", icon: k!("kappa_wrench"), pages: &[
                Spot(k!("kappa_wrench"), "Use it on a pipe's end to set what it does."),
                Note("Plain arm: giving\nWide plate: pulling\nNo arm: disconnected\n\nSparks or swirls: it's moving. Smoke: waiting.\n\nOn a block beside a pipe: the pipes pull from it, or stop."),
                Craft(k!("kappa_wrench"), ""),
            ] },
            Entry { name: "Upgraded Wrench", icon: k!("upgraded_kappa_wrench"), pages: &[
                Spot(k!("upgraded_kappa_wrench"), "Nitori's own: a wrench that holds FE and fires danmaku."),
                Note("Use it in the air to fire.\n\nA hit calls three cells, whose lasers keep to what was hit.\n\nSneak + left-click calls them back."),
                Note("Cell costs\n\nCalling them: 3 VEXP, 10,000 FE\nEach laser: 40,000 FE\n\nThe FE comes from Kappa Cells you carry, then the wrench, then your heart. Better cells hit harder."),
                Note("Sneak and use it in the air to throw a Kappa Alloy. Where it lands stands a laser turret on a Kappa Cell, for 3 minutes. One at a time.\n\nAnother alloy upgrades and repairs it: monsters attack it."),
                Note("Turret costs\n\nLevel 1: 50,000 FE, 2 PE\nLevel 2: 100,000 FE, 3 PE\nLevel 3: 200,000 FE, 4 PE\nLevel 4: 400,000 FE, 6 PE\n\nThe FE comes from the wrench, or else from your heart."),
                Craft(k!("upgraded_kappa_wrench"), "Only Nitori can make it."),
            ] },
            Entry { name: "Pipe upgrades", icon: k!("ultimate_pipe_upgrade"), pages: &[
                Row(&[k!("basic_pipe_upgrade"), k!("improved_pipe_upgrade"), k!("advanced_pipe_upgrade"), k!("ultimate_pipe_upgrade"), k!("infinity_pipe_upgrade")], "Use one on a pulling end."),
                Note("Basic: 16,384 FE, 16 items / 10 ticks\nImproved: 32,768 FE, 16 / 5 ticks\nAdvanced: 65,536 FE, 32 / 5 ticks\nUltimate: 131,072 FE, 64 a tick\nInfinity (creative): all of it"),
                Craft(k!("basic_pipe_upgrade"), ""),
                Craft(k!("ultimate_pipe_upgrade"), ""),
            ] },
            Entry { name: "Chests", icon: k!("diamond_chest"), pages: &[
                Row(&[k!("iron_chest"), k!("gold_chest"), k!("diamond_chest"), k!("obsidian_chest"), k!("netherite_chest")], "54, 81 and 108 slots. Obsidian and netherite stand up to explosions."),
                Row(&[k!("wood_to_iron_chest_upgrade"), k!("iron_to_gold_chest_upgrade"), k!("gold_to_diamond_chest_upgrade"), k!("diamond_to_obsidian_chest_upgrade"), k!("netherite_chest_upgrade")], "Upgrades turn a chest into the next kind in place, its items kept."),
                Note("Two upgrades make a double chest, with twice the slots: use them on a double chest, or on a single one with room beside it.\n\nSneak to keep it single. Two set side by side join."),
                Craft(k!("wood_to_iron_chest_upgrade"), ""),
                Craft(k!("netherite_chest_upgrade"), ""),
            ] },
            Entry { name: "Kappa Terminal", icon: k!("kappa_terminal"), pages: &[
                Spot(k!("kappa_terminal"), "Shows every container its Network Cables reach as one store."),
                Note("Those beside it count too. Search it (@mod too), sort, take and put away.\n\nIt crafts from the store, and JEI's + fills the grid from it."),
                Note("It needs power to take or craft: pipe energy in.\n\nIts second tab: a charge slot, a fast energy furnace and an anvil that runs on power.\n\nMore tabs open the machines on its Universal Controller."),
                Craft(k!("kappa_terminal"), ""),
                Craft(k!("kappa_network_cable"), ""),
            ] },
            Entry { name: "Universal Controller", icon: k!("kappa_universal_controller"), pages: &[
                Network("Racks feed the ports; white pipes feed machines."),
                Note("Dark gold port, back: Network Cables, both ways. Cell racks give power, drive racks give items.\n\nGold port, top: energy pipes, in only.\n\nThe four teal faces take Universal Pipes."),
                Note("A Universal Pipe powers every block it touches. To stop one, sneak and use the Wrench on that face and turn Power off.\n\nIt never pulls items. A terminal on it shows the racks' items."),
                Note("To send items, sneak and use the Wrench on a machine's face on the pipe: click an item for a stack, right-click for one.\n\nA Fill face with set items is sent those on its own."),
                Craft(k!("kappa_universal_controller"), ""),
                Craft(k!("kappa_universal_pipe"), ""),
            ] },
            Entry { name: "Universal Connector", icon: k!("kappa_universal_connector"), pages: &[
                Spot(k!("kappa_universal_connector"), "The far end of a Faith Shrine's network: it uses the controllers it is joined to."),
                Note("Universal Pipes on its red faces carry power and show items, as a controller's do."),
                Note("Gold port, top: power out, to energy pipes or the block there.\n\nOrange port, back: for tanks, to come."),
                Craft(k!("kappa_universal_connector"), ""),
            ] },
        ],
    },
    Category {
        name: "Tools",
        icon: k!("building_gadget"),
        about: "The Metallurgic Infuser and the Building Gadget.",
        entries: &[
            Entry { name: "Metallurgic Infuser", icon: k!("metallurgic_infuser"), pages: &[
                Spot(k!("metallurgic_infuser"), "Infuses items, as Mekanism's: 200 ticks, 20 FE a tick."),
                Note("A diamond or diamond block fills its infuse buffer.\n\nInfuse goes in from the top, the input from the sides, and the output comes out below, so pipes can run it."),
                Craft(k!("metallurgic_infuser"), ""),
            ] },
            Entry { name: "Building Gadget", icon: k!("building_gadget"), pages: &[
                Spot(k!("building_gadget"), "From Building Gadgets. Turned off for now: it has no recipe and does nothing in hand."),
                Note("Up to 32 blocks away. Each block takes one from your inventory and 50 FE. It holds 500,000 FE: charge it in any charger slot.\n\nA blue ghost shows what it will build."),
                Note("Keys:\nG: its menu, 8 modes and settings\nR: range, 1 to 15\nU: undo (the last 10)\nH: anchor what is shown, to build it later"),
            ] },
        ],
    },
    Category {
        name: "Faith",
        icon: k!("faith_shrine"),
        about: "Faith Energy (☆E), the Faith Altar that gathers it, and the Faith Shrine that joins far sites.",
        entries: &[
            Entry { name: "Faith Energy", icon: k!("faith_shrine"), pages: &[
                Note("Faith Energy (☆E) gathers at Faith Altars.\n\nOne ☆E is worth about 400 FE, but ☆E never becomes FE.\n\nIt is for carrying and managing the other energies."),
            ] },
            Entry { name: "The Faith Altar", icon: "arcadiandream:onbashira", pages: &[
                Altar("8 by 8, as Little Maid's altar."),
                Note("Posts: 2 Onbashira Pillars with an Onbashira on top (Arcadian Dream): front row at 3 and 6; both sides at rows 3 and 6.\n\nUse a Plain Shimenawa Rope on an Onbashira Pillar to make the Onbashira."),
                Note("The torii, Touhou Items' Onbashira Pillar, back row:\nlegs at 3 and 6, 3 high\nbeam 2 to 7 on top\none more on each leg\ntop beam 2 to 7\n\nAny side can be the back."),
                Run("Show the altar", "/hm load kappa_faith_altar", "Horizonmatica shows it as ghost blocks where you stand.\n\nMove it with Horizonmatica's tool or /hm move."),
                Note("Forming: it forms by itself when you place its last block, or right-click any of its Onbashira with a gohei or an empty hand. It is yours from then on, and gathers 1 ☆E a minute."),
            ] },
            Entry { name: "Gensokyo Portal", icon: "minecraft:gold_block", pages: &[
                Run("Show the torii", "/hm load gensokyo_portal", "The torii to Gensokyo, with its donation box.\n\nBuild it on the ghost blocks, then offer a Point Item."),
            ] },
            Entry { name: "One pool", icon: k!("heart"), pages: &[
                Note("All your altars share one pool of ☆E. It holds 100,000.\n\nEach Faith Shrine of yours within 50 blocks of your altar makes room for 300 more."),
                Note("A second altar is no faster: it only gathers when the first isn't loaded.\n\nA broken altar stops: form it again."),
                Note("More than your pool holds? Sneak and right-click your altar with an empty hand: every 1,000 ☆E over becomes a Faith Energy Point in your inventory."),
                Note("Right-click your altar with an empty hand for its screen: your faith, whom you're sending to, and the players online as tiles.\n\nNobody is shown where anyone is."),
                Note("Sending: click a player's tile, set 1 to 50 ☆E every 5 ticks with -10, -1, +1 and +10, then Send.\n\nIt goes until you press Stop, leave, or run out. Scroll when there are more players than fit."),
            ] },
            Entry { name: "Faith Energy Point", icon: k!("faith_point"), pages: &[
                Spot(k!("faith_point"), "A point full of faith. The Faith Shrine is crafted with one."),
                Row(&["thkaguyamod:max_doll_point", k!("faith_point")], "Right-click your Faith Altar or one of your Faith Shrines with a Max Doll Point: it takes 100 ☆E and gives a Faith Energy Point."),
                Note("They also come back for faith over what your pool holds: one for every 1,000 ☆E. See One pool."),
                Craft(k!("faith_shrine"), "What it's for."),
            ] },
            Entry { name: "Faith Shrine", icon: k!("faith_shrine"), pages: &[
                Spot(k!("faith_shrine"), "Joins far sites: power and storage, by Faith Energy."),
                Note("Set one down inside your Faith Altar's square: it is the source.\n\nSet others anywhere in the same dimension and join them to it on either one's screen."),
                Note("Each shrine links to Universal Controllers and Universal Connectors within 50 blocks, on its screen.\n\nAll that are linked share their racks and power: open a terminal here, see the store there."),
                Note("Each far shrine costs 1 ☆E every 2 minutes. Out of faith, it is cut off until there is more.\n\nIt keeps the far site loaded while you are online."),
                Note("Within 50 blocks of your Faith Altar, each also makes room for 300 more ☆E in your pool.\n\nIts recipe takes a Faith Energy Point: a Max Doll Point used on your altar, for 100 ☆E."),
                Craft(k!("faith_shrine"), ""),
            ] },
        ],
    },
    Category {
        name: "Dolls",
        icon: k!("doll_charger"),
        about: "Kappa Tech with Alice Dolls: the Doll Charger, Nitori's power, flight and remote control.",
        entries: &[
            Entry { name: "Doll Charger", icon: k!("doll_charger"), pages: &[
                Spot(k!("doll_charger"), "Spends power looking after Alice dolls within 8 blocks: they heal and their love grows."),
                Note("Step on it with PE in a heart that makes its own: it takes 400 PE and keeps it. Its screen shows the PE it holds.\n\nDolls standing on it are charged with that PE."),
                Note("Your heart reads 0 after, but it owes the rest.\n\nIt pays that back at the same pace whatever the heart, then fills again."),
                Craft(k!("doll_charger"), ""),
            ] },
            Entry { name: "Nitori", icon: k!("upgraded_kappa_alloy"), pages: &[
                Note("Nitori runs on FE: 100 a block, her own 10,000, and her battery.\n\nA charged Kappa Cell in her battery slot powers her."),
                Note("She builds your Horizonmatica placement with blocks from the chest by her anchor.\n\nA Doll Charger beside her anchor is her home: she charges on it."),
                Craft("alice_dolls:nitori_doll", "Her doll, when Alice Dolls is installed."),
            ] },
            Entry { name: "Remote control", icon: k!("remote_controller"), pages: &[
                Row(&[k!("remote_controller"), k!("remote_receiver"), k!("camera_extension")], "Give Nitori a Remote Receiver in her chip row, and a Camera Extension to see through her eyes."),
                Note("Use the Remote Controller on her within 64 blocks: play her as a second player who only builds. Jump twice to fly.\n\nHold use to build; the number keys pick her slot. Tab lets her go."),
                Craft(k!("remote_controller"), ""),
                Craft(k!("remote_receiver"), ""),
                Craft(k!("camera_extension"), ""),
            ] },
            Entry { name: "Flight and PE", icon: k!("pe_generator_balanced"), pages: &[
                Note("Jump twice to fly as her: 2 FE a tick.\n\nA PE Generator in her slots flies her free: filled once from her point items, it then makes its own. A point lasts 20 s aloft."),
                Row(&[k!("pe_generator_recharge"), k!("pe_generator_balanced"), k!("pe_generator_capacity")], "Recharge: 60 PE, quick to refill\nBalanced: 100 PE\nCapacity: 160 PE, slow to refill"),
                Craft(k!("pe_generator_balanced"), ""),
            ] },
        ],
    },
    Category {
        name: "Your Heart and VEXP",
        icon: k!("vexp_converter"),
        about: "The heart every player carries, Virtual Experience (VEXP) and Point Energy.",
        entries: &[
            Entry { name: "Your heart", icon: k!("heart"), pages: &[
                Spot(k!("heart"), "It sits in Curios' Heart slot and never leaves you, not even when you die."),
                Note("It holds your Virtual Experience (the blue +N) and your Point Energy, and its tooltip shows both.\n\nIts name is who you are."),
                Note("Nitori, and any kappa, uses less FE: Kappa tools cost them less, and their heart holds FE for the tools to draw on.\n\nSneak-click a cell or server with an empty hand to fill it."),
                Note("A Nitori Doll on your back cuts the cost a little more, for anyone.\n\nOther hearts hold their own things: its tooltip says what yours does."),
            ] },
            Entry { name: "Heart PE", icon: k!("pe_apple"), pages: &[
                Note("Your heart holds PE for flight: how much depends on who you are."),
                Note("Where you can fly it shows over your hotbar as purple stars, one a PE: in Gensokyo, or the Overworld if a command allows it."),
                Note("Caps Lock flies and lands. Flying spends PE; on the ground it fills again.\n\nRun it dry and it locks for a while, its stars red, before it fills."),
                Note("A new heart is asleep. It makes nothing, and its PE can't be spent, until it is filled once.\n\nThen it makes its own for good."),
                Spot(k!("pe_apple"), "Eat it: 3 VEXP becomes PE in your heart, 3 for the smallest, more for bigger ones. You need 3 VEXP."),
                Note("PE Apples are rare in structure chests, rarer than diamonds."),
                Craft(k!("pe_apple"), ""),
                Note("A Doll Charger takes 400 PE from a heart that makes its own, and keeps it.\n\nThe heart reads 0 after, but owes the rest, and pays it back before it fills."),
            ] },
            Entry { name: "Who you are", icon: "minecraft:player_head", pages: &[
                Note("Who you play in Lunatic shapes your heart, and some characters have something of their own besides.\n\nFind out by playing them."),
            ] },
            Entry { name: "What is VEXP?", icon: "minecraft:experience_bottle", pages: &[
                Note("Virtual Experience is experience that lives in your heart instead of your level bar.\n\nIt shows as a blue +N. Magic spends it before your real levels, so you keep those for enchanting."),
                Note("What spends it:\n- brooms (a tenth of a level)\n- spells\n- Touhou Items' spell cards\n- Yukari's gaps: 1 halves what a trip does to you\n\nWhen it runs out, they take normal experience again."),
                Note("What doesn't:\nLunatic's broom manual, the chisel and Yuuka's flight still take normal experience.\n\nIt is kept in tenths of a level and stays with you when you die."),
            ] },
            Entry { name: "VEXP Converter", icon: k!("vexp_converter"), pages: &[
                Spot(k!("vexp_converter"), "Makes 1 level of VEXP from 500,000 FE, or from a max point and a power item (5 seconds)."),
                Row(&["arcadiandream:max_point_item", "thkaguyamod:max_doll_point", "arcadiandream:power_item", "thkaguyamod:small_power_item"], "Max points and power items it takes."),
                Note("Its Heart button sends the levels to you: the heart of whoever pressed it last. It waits while you are away, keeping what it was given.\n\nMax points go in from the top, power items from the sides and below."),
                Craft(k!("vexp_converter"), ""),
            ] },
        ],
    },
];

/// Where the reader is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    Home,
    /// A category and the spread of its entry list.
    Category(usize, usize),
    /// A category, an entry and the spread.
    Entry(usize, usize, usize),
}

static VIEW: Mutex<View> = Mutex::new(View::Home);

/// What a click on an area does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Act {
    Category(usize),
    Entry(usize, usize),
    Next,
    Prev,
    Back,
    Run(&'static str),
}

// The spread: two pages of the vanilla book side by side.
const PAGE_W: f32 = 146.0;
const W: f32 = PAGE_W * 2.0;
const H: f32 = 180.0;
/// The text column: kept off the binding's stitches by `GUTTER`, off the outer edges by `EDGE`.
const CW: f32 = PAGE_W - EDGE - GUTTER;
const EDGE: f32 = 16.0;
const GUTTER: f32 = 22.0;
const TOP: f32 = 14.0;
const LINE: f32 = 9.0;
const ROW: f32 = 18.0;
/// The contents page's rows: nine categories above the arrows.
const HOME_ROW: f32 = 14.0;
/// Entries a list page holds.
const LIST: usize = 7;

const INK: u32 = 0xFF20_1A12;
const TITLE: u32 = 0xFF1F_5F5A;
const FAINT: u32 = 0xFF6B_5E4A;
const HOVER: u32 = 0x3020_6A64;

fn origin(rect: [f32; 4]) -> [f32; 2] {
    [(rect[0] + (rect[2] - W) / 2.0).round(), (rect[1] + (rect[3] - H) / 2.0).round()]
}

/// The left (0) or right (1) page's content left edge.
fn page_x(o: [f32; 2], side: usize) -> f32 {
    if side == 0 { o[0] + EDGE } else { o[0] + PAGE_W + GUTTER }
}

fn inside(r: [f32; 4], m: [f32; 2]) -> bool {
    m[0] >= r[0] && m[0] < r[0] + r[2] && m[1] >= r[1] && m[1] < r[1] + r[3]
}

fn spreads(pages: usize) -> usize {
    pages.div_ceil(2).max(1)
}

fn list_spreads(entries: usize) -> usize {
    entries.div_ceil(LIST).max(1)
}

/// The clickable areas of a view.
fn areas(view: View, o: [f32; 2]) -> Vec<([f32; 4], Act)> {
    let mut out = Vec::new();
    let next = [o[0] + W - 27.0 - 23.0, o[1] + H - 27.0, 23.0, 13.0];
    let prev = [o[0] + 27.0, o[1] + H - 27.0, 23.0, 13.0];
    let back = [page_x(o, 0) + CW / 2.0 - 16.0, o[1] + H - 26.0, 32.0, 12.0];
    match view {
        View::Home => {
            for (i, _) in BOOK.iter().enumerate() {
                let y = o[1] + TOP + 15.0 + i as f32 * HOME_ROW;
                out.push(([page_x(o, 1) - 2.0, y - 1.0, CW + 4.0, HOME_ROW], Act::Category(i)));
            }
        }
        View::Category(c, s) => {
            let entries = BOOK[c].entries.len();
            for i in s * LIST..((s + 1) * LIST).min(entries) {
                let y = o[1] + TOP + 16.0 + (i - s * LIST) as f32 * ROW;
                out.push(([page_x(o, 1) - 2.0, y - 1.0, CW + 4.0, ROW], Act::Entry(c, i)));
            }
            if s + 1 < list_spreads(entries) {
                out.push((next, Act::Next));
            }
            if s > 0 {
                out.push((prev, Act::Prev));
            }
            out.push((back, Act::Back));
        }
        View::Entry(c, e, s) => {
            let pages = BOOK[c].entries[e].pages;
            for side in 0..2 {
                let i = s * 2 + side;
                if let Some(Run(_, command, _)) = pages.get(i) {
                    out.push((run_button(page_x(o, side), o[1] + TOP + if i == 0 { 16.0 } else { 0.0 }), Act::Run(command)));
                }
            }
            if s + 1 < spreads(BOOK[c].entries[e].pages.len()) {
                out.push((next, Act::Next));
            }
            if s > 0 {
                out.push((prev, Act::Prev));
            }
            out.push((back, Act::Back));
        }
    }
    out
}

fn run_button(x: f32, y: f32) -> [f32; 4] {
    [x + CW / 2.0 - 45.0, y, 90.0, 14.0]
}

static TO_RUN: Mutex<Option<&'static str>> = Mutex::new(None);

/// A command a guide button asked for, sent as the reader on the client's tick.
pub fn client_tick(host: &mut dyn ClientHost) {
    let Some(command) = TO_RUN.lock().ok().and_then(|mut r| r.take()) else { return };
    if host.send_chat(command).is_err() {
        let _ = host.open_chat(command);
    }
}

fn apply(view: View, act: Act) -> View {
    match (view, act) {
        (v, Act::Run(_)) => v,
        (_, Act::Category(c)) => View::Category(c, 0),
        (_, Act::Entry(c, e)) => View::Entry(c, e, 0),
        (View::Category(c, s), Act::Next) => View::Category(c, (s + 1).min(list_spreads(BOOK[c].entries.len()) - 1)),
        (View::Category(c, s), Act::Prev) => View::Category(c, s.saturating_sub(1)),
        (View::Entry(c, e, s), Act::Next) => View::Entry(c, e, (s + 1).min(spreads(BOOK[c].entries[e].pages.len()) - 1)),
        (View::Entry(c, e, s), Act::Prev) => View::Entry(c, e, s.saturating_sub(1)),
        (View::Entry(c, e, _), Act::Back) => View::Category(c, e / LIST),
        (View::Category(..), Act::Back) | (View::Home, _) => View::Home,
    }
}

fn change(act: Act) {
    if let Act::Run(command) = act {
        TO_RUN.lock().ok().map(|mut r| *r = Some(command));
        return;
    }
    if let Ok(mut v) = VIEW.lock() {
        *v = apply(*v, act);
    }
}

/// Whether the open screen is the guide.
pub fn ours(host: &dyn ClientHost, screen: &mod_api::ScreenView<'_>) -> bool {
    screen.id == "mod" && host.mod_screen() == Some(MOD_ID) && !crate::altar_screen::is_open() && !crate::shrine_screen::is_open()
}

/// Opens the guide where the reader left it.
pub fn open(host: &mut dyn ClientHost) {
    crate::altar_screen::forget();
    crate::shrine_screen::forget();
    if host.mod_screen() != Some(MOD_ID) {
        host.mod_screen_open(MOD_ID);
    }
}

pub fn pressed(rect: [f32; 4], mouse: [f32; 2], button: i32) {
    if button == 1 {
        change(Act::Back);
        return;
    }
    if button != 0 {
        return;
    }
    let view = VIEW.lock().map(|v| *v).unwrap_or(View::Home);
    if let Some((_, act)) = areas(view, origin(rect)).into_iter().find(|(r, _)| inside(*r, mouse)) {
        change(act);
    }
}

pub fn scrolled(by: f64) {
    if by > 0.0 {
        change(Act::Prev);
    } else if by < 0.0 {
        change(Act::Next);
    }
}

/// True when the key was the guide's.
pub fn key(key: &str) -> bool {
    match key {
        "key.keyboard.right" | "key.keyboard.page.down" => change(Act::Next),
        "key.keyboard.left" | "key.keyboard.page.up" => change(Act::Prev),
        "key.keyboard.backspace" => change(Act::Back),
        _ => return false,
    }
    true
}

fn item_key(host: &dyn ClientHost, id: &str) -> Option<mod_api::ItemKey> {
    host.item_key(&Identifier::parse(id).ok()?)
}

/// `text` wrapped to `width` pixels; blank lines kept.
fn wrap(d: &dyn DrawContext, text: &str, width: f32) -> Vec<String> {
    let mut lines = Vec::new();
    for para in text.split('\n') {
        let mut line = String::new();
        for word in para.split(' ') {
            let tried = if line.is_empty() { word.to_owned() } else { format!("{line} {word}") };
            if d.text_width(&tried) > width && !line.is_empty() {
                lines.push(std::mem::take(&mut line));
                line = word.to_owned();
            } else {
                line = tried;
            }
        }
        lines.push(line);
    }
    lines
}

/// What a draw found under the mouse.
struct Draw<'a> {
    host: &'a dyn ClientHost,
    d: &'a mut dyn DrawContext,
    mouse: [f32; 2],
    hovered: Option<ItemStack>,
}

impl Draw<'_> {
    fn text(&mut self, text: &str, x: f32, y: f32, argb: u32) {
        self.d.text(text, [x, y], argb, false);
    }

    fn centred(&mut self, text: &str, x: f32, w: f32, y: f32, argb: u32) {
        let tw = self.d.text_width(text);
        self.text(text, (x + (w - tw) / 2.0).round(), y, argb);
    }

    /// Wrapped text from `y`; returns where it ends.
    fn body(&mut self, text: &str, x: f32, mut y: f32, bottom: f32) -> f32 {
        if text.is_empty() {
            return y;
        }
        for line in wrap(&*self.d, text, CW) {
            if y + LINE > bottom {
                break;
            }
            self.text(&line, x, y, INK);
            y += LINE;
        }
        y
    }

    fn item(&mut self, id: &str, x: f32, y: f32, size: f32) {
        let Some(key) = item_key(self.host, id) else { return };
        let Some(stack) = ItemStack::new(key, 1) else { return };
        self.d.item_stack(&stack, [x, y], size);
        if inside([x, y, size, size], self.mouse) {
            self.hovered = Some(stack);
        }
    }

    /// A slot as the inventory draws it, 18 by 18 at (`x`, `y`), with `id` in it.
    fn slot(&mut self, id: &str, x: f32, y: f32) {
        self.d.fill([x, y, 18.0, 18.0], 0xFF37_3737);
        self.d.fill([x + 1.0, y + 1.0, 17.0, 17.0], 0xFFFF_FFFF);
        self.d.fill([x + 1.0, y + 1.0, 16.0, 16.0], 0xFF8B_8B8B);
        if !id.is_empty() {
            self.item(id, x + 1.0, y + 1.0, 16.0);
        }
    }

    fn rule(&mut self, x: f32, y: f32) {
        self.d.fill([x + 8.0, y, CW - 16.0, 1.0], 0x6040_3020);
    }

    fn name(&self, id: &str) -> String {
        item_key(self.host, id)
            .and_then(|k| ItemStack::new(k, 1))
            .map(|s| self.host.hover_name(&s))
            .unwrap_or_else(|| id.rsplit(':').next().unwrap_or(id).replace('_', " "))
    }
}

/// The vanilla book's page art: the right page as it is, the left one mirrored.
fn background(d: &mut dyn DrawContext, o: [f32; 2]) {
    let src = [20.0, 1.0, PAGE_W, H];
    let drawn = d.sprite("gui/book", src, [o[0] + PAGE_W, o[1], PAGE_W, H], None);
    if drawn {
        // Mirrored a column at a time: the GUI draw has no flip.
        for col in 0..PAGE_W as usize {
            let u = src[0] + PAGE_W - 1.0 - col as f32;
            d.sprite("gui/book", [u, src[1], 1.0, H], [o[0] + col as f32, o[1], 1.0, H], None);
        }
    } else {
        // No book art: plain parchment.
        d.fill([o[0] - 2.0, o[1] - 2.0, W + 4.0, H + 4.0], 0xFF5A_3D22);
        d.fill([o[0], o[1], W, H], 0xFFF2_E6C4);
        d.fill([o[0] + PAGE_W - 1.0, o[1], 2.0, H], 0xFFC9_B48A);
    }
}

fn arrow(dr: &mut Draw<'_>, r: [f32; 4], forward: bool) {
    let hot = inside(r, dr.mouse);
    let name = match (forward, hot) {
        (true, false) => "widget/page_forward",
        (true, true) => "widget/page_forward_highlighted",
        (false, false) => "widget/page_backward",
        (false, true) => "widget/page_backward_highlighted",
    };
    if !dr.d.sprite(name, [0.0, 0.0, 23.0, 13.0], r, None) {
        dr.text(if forward { ">" } else { "<" }, r[0] + 8.0, r[1] + 3.0, if hot { TITLE } else { INK });
    }
}

pub fn draw(host: &dyn ClientHost, d: &mut dyn DrawContext, rect: [f32; 4], mouse: [f32; 2]) {
    let view = VIEW.lock().map(|v| *v).unwrap_or(View::Home);
    let o = origin(rect);
    background(d, o);
    let mut dr = Draw { host, d, mouse, hovered: None };
    let areas = areas(view, o);
    for (r, act) in &areas {
        match act {
            Act::Next => arrow(&mut dr, *r, true),
            Act::Prev => arrow(&mut dr, *r, false),
            Act::Back => {
                let hot = inside(*r, mouse);
                dr.centred("Back", r[0], r[2], r[1] + 2.0, if hot { TITLE } else { FAINT });
            }
            Act::Run(_) => {}
            _ if inside(*r, mouse) => dr.d.fill(*r, HOVER),
            _ => {}
        }
    }
    let bottom = o[1] + H - 28.0;
    let (lx, rx, top) = (page_x(o, 0), page_x(o, 1), o[1] + TOP);
    match view {
        View::Home => {
            dr.centred("Kappa Guide", lx, CW, top, TITLE);
            dr.centred("Nitori's notes", lx, CW, top + 10.0, FAINT);
            dr.item(crate::guide::GUIDE, lx + CW / 2.0 - 16.0, top + 24.0, 32.0);
            dr.body("Everything Kappa Tech makes and does, and how it ties in with Gensokyo's other mods.\n\nPick a category.", lx, top + 62.0, bottom + 18.0);
            dr.centred("Contents", rx, CW, top, TITLE);
            dr.rule(rx, top + 10.0);
            for (i, c) in BOOK.iter().enumerate() {
                let y = top + 15.0 + i as f32 * HOME_ROW;
                dr.item(c.icon, rx, y - 1.0, 13.0);
                dr.text(c.name, rx + 17.0, y + 2.0, INK);
            }
        }
        View::Category(c, s) => {
            let cat = &BOOK[c];
            dr.centred(cat.name, lx, CW, top, TITLE);
            dr.rule(lx, top + 10.0);
            dr.item(cat.icon, lx + CW / 2.0 - 12.0, top + 16.0, 24.0);
            dr.body(cat.about, lx, top + 46.0, bottom);
            dr.centred("Entries", rx, CW, top, TITLE);
            dr.rule(rx, top + 10.0);
            for i in s * LIST..((s + 1) * LIST).min(cat.entries.len()) {
                let y = top + 16.0 + (i - s * LIST) as f32 * ROW;
                let e = &cat.entries[i];
                dr.item(e.icon, rx, y, 16.0);
                dr.text(e.name, rx + 20.0, y + 4.0, INK);
            }
        }
        View::Entry(c, e, s) => {
            let entry = &BOOK[c].entries[e];
            for side in 0..2 {
                let i = s * 2 + side;
                let Some(page) = entry.pages.get(i) else { continue };
                let x = page_x(o, side);
                let mut y = top;
                if i == 0 {
                    dr.centred(entry.name, x, CW, y, TITLE);
                    dr.rule(x, y + 10.0);
                    y += 16.0;
                }
                page_draw(&mut dr, page, x, y, bottom);
            }
        }
    }
    if let Some(stack) = dr.hovered.take() {
        let name = host.hover_name(&stack);
        let _ = dr.d.gui_tooltip(&[Text::literal(name)], mouse);
    }
}

fn page_draw(dr: &mut Draw<'_>, page: &Page, x: f32, mut y: f32, bottom: f32) {
    match page {
        Note(body) => {
            dr.body(body, x, y, bottom);
        }
        Spot(id, body) => {
            dr.d.fill([x + CW / 2.0 - 22.0, y, 44.0, 44.0], 0x2830_2010);
            dr.item(id, x + CW / 2.0 - 20.0, y + 2.0, 40.0);
            y += 48.0;
            let name = dr.name(id);
            dr.centred(&name, x, CW, y, TITLE);
            dr.body(body, x, y + 12.0, bottom);
        }
        Craft(result, body) => {
            let recipe = RECIPES.iter().find(|r| r.0 == *result);
            let name = dr.name(result);
            dr.centred(&name, x, CW, y, TITLE);
            y += 11.0;
            let gx = x + (CW - (54.0 + 22.0 + 18.0)) / 2.0;
            match recipe {
                Some((_, count, shapeless, grid)) => {
                    for (i, cell) in grid.iter().enumerate() {
                        dr.slot(cell, gx + (i % 3) as f32 * 18.0, y + (i / 3) as f32 * 18.0);
                    }
                    dr.text("→", gx + 58.0, y + 23.0, FAINT);
                    dr.slot(result, gx + 76.0, y + 18.0);
                    if *count > 1 {
                        let n = count.to_string();
                        let nx = gx + 93.0 - dr.d.text_width(&n);
                        dr.d.text(&n, [nx, y + 28.0], 0xFFFF_FFFF, true);
                    }
                    if *shapeless {
                        dr.centred("shapeless", x, CW, y + 57.0, FAINT);
                        y += 10.0;
                    }
                }
                None => {
                    dr.text("(no crafting recipe)", gx, y + 20.0, FAINT);
                }
            }
            dr.body(body, x, y + 58.0, bottom);
        }
        Infuse(input, infuse, mb, output, body) => {
            dr.item(k!("metallurgic_infuser"), x + CW / 2.0 - 8.0, y, 16.0);
            y += 20.0;
            let gx = x + (CW - 96.0) / 2.0;
            dr.slot(input, gx, y);
            dr.slot(infuse, gx, y + 22.0);
            let amount = format!("{mb} mB");
            dr.text(&amount, gx + 21.0, y + 27.0, FAINT);
            dr.text("→", gx + 46.0, y + 5.0, FAINT);
            dr.slot(output, gx + 66.0, y);
            let name = dr.name(output);
            dr.centred(&name, x, CW, y + 44.0, TITLE);
            dr.body(body, x, y + 56.0, bottom);
        }
        Altar(body) => {
            altar(dr, x + CW / 2.0, y + 6.0);
            dr.body(body, x, y + 84.0, bottom);
        }
        Row(items, body) => {
            let per = 6usize;
            for (row, chunk) in items.chunks(per).enumerate() {
                let w = chunk.len() as f32 * 19.0 - 1.0;
                let sx = x + (CW - w) / 2.0;
                for (i, id) in chunk.iter().enumerate() {
                    dr.slot(id, sx + i as f32 * 19.0, y + row as f32 * 20.0);
                }
            }
            y += items.len().div_ceil(per) as f32 * 20.0 + 4.0;
            dr.body(body, x, y, bottom);
        }
        Network(body) => {
            let x0 = x + (CW - 104.0) / 2.0;
            let col = |n: f32| x0 + n * 19.0;
            dr.slot(k!("kappa_server"), col(0.0), y);
            dr.slot(k!("kappa_energy_pipe"), col(1.0), y);
            dr.text("↘", col(2.0) + 1.0, y + 9.0, FAINT);
            dr.slot(k!("kappa_universal_controller"), col(2.0) + 10.0, y + 20.0);
            dr.slot(k!("kappa_universal_pipe"), col(3.0) + 10.0, y + 20.0);
            dr.slot(k!("kappa_terminal"), col(4.0) + 10.0, y);
            dr.slot(k!("kappa_boiler"), col(4.0) + 10.0, y + 40.0);
            dr.slot(k!("kappa_server"), col(0.0), y + 40.0);
            dr.slot(k!("kappa_network_cable"), col(1.0), y + 40.0);
            dr.text("↗", col(2.0) + 1.0, y + 33.0, FAINT);
            dr.text("cells", col(0.0) - 1.0, y + 20.0 + 5.0, FAINT);
            dr.body(body, x, y + 62.0, bottom);
        }
        Run(label, command, body) => {
            let r = run_button(x, y);
            let hot = inside(r, dr.mouse);
            dr.d.fill(r, if hot { 0xFF2E_6B2E } else { 0xFF3C_5A2A });
            dr.d.fill([r[0] + 1.0, r[1] + 1.0, r[2] - 2.0, r[3] - 2.0], if hot { 0xFF4F_9A45 } else { 0xFF5C_7D3E });
            dr.centred(&format!("[{label}]"), r[0], r[2], r[1] + 3.0, 0xFFFF_FFFF);
            dr.centred(command, x, CW, y + 18.0, FAINT);
            dr.body(body, x, y + 30.0, bottom);
        }
    }
}

/// The Faith Altar's blocks (`gen_content.py`'s `altar_cells`): x across, y up, z from the front.
fn altar_cells() -> Vec<([i32; 3], &'static str)> {
    let (post, top, torii) = ("arcadiandream:onbashira_pillar", "arcadiandream:onbashira", "thkaguyamod:onbashira_pillar");
    let mut cells = Vec::new();
    for (x, z) in [(2, 0), (5, 0), (0, 2), (7, 2), (0, 5), (7, 5)] {
        cells.push(([x, 0, z], post));
        cells.push(([x, 1, z], post));
        cells.push(([x, 2, z], top));
    }
    for x in [2, 5] {
        for y in [0, 1, 2, 4] {
            cells.push(([x, y, 7], torii));
        }
    }
    for y in [3, 5] {
        for x in 1..7 {
            cells.push(([x, y, 7], torii));
        }
    }
    cells
}

/// The altar seen from its front corner, as a guide book's multiblock page shows one: block icons
/// back to front on a grass floor, centred on `cx`.
fn altar(dr: &mut Draw<'_>, cx: f32, top: f32) {
    const S: f32 = 10.0;
    let at = |[x, y, z]: [i32; 3]| {
        // z turned so the torii, at the back, is drawn first.
        let zf = 7 - z;
        (cx + (x - zf) as f32 * 4.5 - S / 2.0, top + 30.0 + (x + zf) as f32 * 2.3 - y as f32 * 5.6)
    };
    let mut cells: Vec<([i32; 3], &str)> = (0..8).flat_map(|x| (0..8).map(move |z| ([x, -1, z], "minecraft:grass_block"))).collect();
    cells.extend(altar_cells());
    cells.sort_by_key(|([x, y, z], _)| (x + (7 - z), *y));
    for (pos, id) in cells {
        let (px, py) = at(pos);
        dr.item(id, px, py, S);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// About 6 pixels a character in the 108 a page has.
    fn lines(text: &str) -> usize {
        text.split('\n').map(|p| 1 + p.chars().count().saturating_sub(1) / 18).sum()
    }

    #[test]
    fn every_page_fits_its_page() {
        let mut over = Vec::new();
        for c in BOOK {
            if lines(c.about) > 10 {
                over.push(format!("{} (about)", c.name));
            }
            assert!(c.entries.len() <= LIST * 2, "{}", c.name);
            for e in c.entries {
                for (i, p) in e.pages.iter().enumerate() {
                    let room = if i == 0 { 12 } else { 14 };
                    let (text, used) = match p {
                        Note(t) => (t, 0),
                        Spot(_, t) => (t, 7),
                        Craft(_, t) => (t, 9),
                        Infuse(.., t) => (t, 8),
                        Altar(t) => (t, 10),
                        Row(items, t) => (t, 2 * items.len().div_ceil(6) + 1),
                        Run(_, _, t) => (t, 4),
                        Network(t) => (t, 7),
                    };
                    if lines(text) + used > room {
                        over.push(format!("{} page {} ({} lines)", e.name, i + 1, lines(text) + used));
                    }
                }
            }
        }
        assert!(over.is_empty(), "too long: {over:#?}");
    }

    #[test]
    fn every_kappa_crafting_page_has_its_recipe() {
        for c in BOOK {
            for e in c.entries {
                for p in e.pages {
                    if let Craft(id, _) = p
                        && id.starts_with("kappa_tech:")
                    {
                        assert!(RECIPES.iter().any(|r| r.0 == *id), "no recipe for {id}");
                    }
                }
            }
        }
    }

    #[test]
    fn the_reader_moves_and_goes_back() {
        let v = apply(View::Home, Act::Category(2));
        assert_eq!(v, View::Category(2, 0));
        // The Kappa Boiler: three pages, two spreads.
        let v = apply(v, Act::Entry(2, 2));
        assert_eq!(v, View::Entry(2, 2, 0));
        let v = apply(v, Act::Next);
        assert_eq!(v, View::Entry(2, 2, 1));
        let v = apply(v, Act::Next);
        assert_eq!(v, View::Entry(2, 2, 1), "no spread past the last");
        assert_eq!(apply(v, Act::Back), View::Category(2, 0));
        assert_eq!(apply(View::Category(2, 0), Act::Back), View::Home);
    }

    #[test]
    fn the_altar_button_asks_for_its_command() {
        let (c, e) = BOOK.iter().enumerate().find_map(|(c, cat)| cat.entries.iter().position(|e| e.name == "The Faith Altar").map(|e| (c, e))).unwrap();
        let i = BOOK[c].entries[e].pages.iter().position(|p| matches!(p, Run(..))).unwrap();
        let o = [0.0, 0.0];
        let side = i % 2;
        let r = run_button(page_x(o, side), o[1] + TOP + if i == 0 { 16.0 } else { 0.0 });
        let found = areas(View::Entry(c, e, i / 2), o).into_iter().find(|(a, _)| inside(*a, [r[0] + 5.0, r[1] + 5.0])).map(|a| a.1);
        assert_eq!(found, Some(Act::Run("/hm load kappa_faith_altar")));
    }

    #[test]
    fn a_click_finds_its_area() {
        let rect = [0.0, 0.0, 480.0, 270.0];
        let o = origin(rect);
        let first = areas(View::Home, o)[0].0;
        assert_eq!(areas(View::Home, o).len(), BOOK.len());
        let at = [first[0] + 4.0, first[1] + 4.0];
        assert!(inside(first, at));
        assert_eq!(apply(View::Home, areas(View::Home, o)[0].1), View::Category(0, 0));
    }
}
