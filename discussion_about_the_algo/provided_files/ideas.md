# The algorithm, its analogies and its principles, without Minecraft

One document for working on the algorithm on simple cases, from scratch. The ideas come from the Minecraft project and are written here for any world that has a law of motion, places with different properties, and tools that change how you move.

Sources: his words in `archive/register.md` (S1–S233, X1–X16), `archive/turns/inbox.md` (18 November to 8 December), the Antigravity conversation of 1–8 December, every message of his in the Claude Code, Antigravity and Codex Desktop transcripts on this PC and in his exported chats (section 3b), `map/`, and the version of `map/architecture.md` and `map/detail/representation.md` from before commit `95204318` (24 November). That commit replaced the joint, the set, the cut and the compose with a description of a search. They are restored here in section 5.

His words are quoted verbatim, with their key. Each quote is followed by what it means in a world that isn't Minecraft.

---

## 1. The goal

"make minecraft's best path tracing algo in the world, which means we'll have to go first principle, it should be extremely fast to run and get to the point in the shortest amount of time T" (S6). "this is meant to be world class, garbage in, garbage out." (X1)

**In any world:** an agent with a body, a law of motion and a kit of tools must reach a goal B. The score is **T**: the time from the command to arrival with the world restored, **thinking included**. "we want to minimize T simple as that where thinking time is included" (S90). T is reported as a distribution and its tails, never as an average alone.

**The two extremes, held at once** (S131): a straight line of a million units across open ground, and the most convoluted tool-heavy 3D course with many precise mechanics chained over great spans. "but to the bot it should not look like that" (S166). One mechanism serves both. "the terrains complexity should be a mirror of compute's complexity" (S131).

**The litmus test** (S32): "it would be fast and with emergent properties always breaking our tests because it thinks outside the box because it is able to combine functions like legos, alien like thinking and rediscovering things elite performers use."

---

## 2. Principles

1. **T is the one currency, thinking included.** "basically this is an optimization problem in spacetime where we're trying to reduce T under the limits of the what the space allows us" (S6). "your goal is to coalesce everything into something holistically optimal, this is why i collapsed the problem down to T." (X2) Health, hunger and inventory are resources spent in T, not separate objectives.
2. **First principles, by problem type.** "properly define the problem and actors and based on that find the best solution not starting from things that already exist" (X2). "you don't need to see someone having done it, first principle and fermi already tell you that" (S37).
3. **Fermi floor first.** A gap of orders of magnitude between the floor and what is measured means the representation is wrong. "i'm pretty sure we're orders of magnitude too high" (S111).
4. **Representation first; the search must be trivial.** "the most important part so far is how we should represent things so that we can make the path search trivial and obvious" (X2). "like i said many times they shall be trivial, i'm pressing my words here." (X4)
5. **One mechanism.** "we can't have two paths like that "easy" or "hard" it should be the same mechanism" (S161). No special case, no second path, no patch. Fallbacks exist only where the law is incomplete (Dec 1). A fix bolted onto a claim means the claim is wrong.
6. **The simplest form.** "be careful to not overthink it and come to the simplest form possible, we're looking at many things but the resulting idea will be genuinely simple." (X4) Question the requirement, delete, then simplify. Complexity itself is moved, not removed: "you always move the complexity never remove it but you can break down complexity in a way that it is easier to manage in shapes where it becomes easy."
7. **The best compute is no compute; reuse it.** "The best compute is no compute." (X2) "I don't think we can just always recompute things we need to resuse that compute" (S6). "I don't want to have to recompute a whole region because one block changed" (X2).
8. **Store the generator.** "we need to store the generative function of things" (S6). Never relearn what is known: "if there's relearning that means either the application of the learning is bad or the learning itself is bad" (S230).
9. **Precision only where a decision can flip.** "the algo should not get lost in minute details when big ones could be better but sometimes like in chess minute details do matter." (X2) "no over-precision we spend compute where we need it" (S230).
10. **No made-up numbers.** "you know how i hate made up numbers" (S67). Sizes, distances and thresholds emerge from the problem (Dec 2: "I hate fake numbers"). Think in worst cases, not averages (Dec 8). What he hates is precise: "static numbers driving dynamical systems, the position of a bridge is fine."
11. **Good enough, with feedback.** "humans run they have a cheap model with error bars in their head and update based on feedback from its sensors." (X2) "we need to know when we can make mistakes simple as that, it's a resource allocation problem with time, bytes and compute" (X2).
12. **Mistakes have shapes.** "there's a certain convexity to them" (S6). An irreversible loss is a barrier, never a price. But death is not irreversible where there is a respawn: "No it has no **T = ∞**  that's not true it depends on where it respawn." (30 Nov) It is priced like any transition, and infinite only where the task forbids it (section 3b).
13. **Ready for sudden commands.** "multiple commands can and will be used changing plans all of the sudden and we should be ready for it." (S6)
14. **Leave no damage.** "the world must be the same after the bot reaches point B" (S32). An edit is allowed if it is undone before arrival.
15. **Everything said compounds.** "do not underestimate any single thing that i say they are all with purpose and not thrown away." (S6)
16. **Bottom-up.** "layers after layers starting from the most fundamental things is the proper way to go, bottom-up leads to better emergence rather than top-down which tends to be a set of wishes grounded in thoughts and prayers" (S191).
17. **Get the simplest case right first.** "it is important to get even the simplest case right, if we can't make them right the rest will compound badly" (S187).
18. **The judge is the world, and measurement comes before claims.** Raw numbers; say what isn't done.

From his Emergent Space principles: compute only surprises; everything emerges, no catalogue of tricks; symmetry is compression; nothing goes faster than c (the kit's top speed bounds T and where a change can matter); each scale resolves what matters at that scale; rough first, refine only where a certificate could break; a failed experiment kills the configuration, never the method; the p95 and p99 matter, not the average.

---

## 3. His analogies

Grouped by idea. Each one: his words, then what it means for the algorithm in a general world.

### 3.1 The clay mug: shape the space so the problem solves itself

"my algo for thinking is always do the least amount of compute by having the shape of the space itself solving the problem and having to do the least amount of work, a straight line, all of this cost compute but you need to spend compute in a way that changes things for the best so akin to how i can model clay in a mug shape so that it holds my coffee and doesn't spill it instead of using the clay as a scraper to move it." (X6)

"normally the gold of this project is to fold and unfold the space in such a way that going A to B has its geodesic a straight line in the bot's world model" (30 November). "this is why this project is called path tracing because you just trace a straight line on the map because it is unfolded with your kit in mind in a way that makes it trivial to find the way." (24 November)

**Means:** the work goes into the representation, not the search. Once the space is shaped under the kit, the route is a straight line in it. If the algorithm is searching hard, the space is shaped wrong.

### 3.2 The bike and the bucket: capabilities reshape the space

"possessing the bucket changes the space itself placing the bucket is just a movement not a thinking action, very different thing. for example being on a bike changes how i look at the space effectively equivalent to changing it because i can do more." (X5)

"There's where the player is and where it can reach conditioned by its toolkit and how it interacts with the terrain, it's basically function composition or something." (X4)

"having access to a pickaxe changes many things of a certain type while having a block allows you to look further because you can use it to jump" (X4).

"what the hell is even a mode walking is just a tool among other we get rid of modes" (Dec 2). "it's just another tool to me no?" (on regimes, 26 November)

**Means:** a tool is not an action to search over. Holding it changes the metric of the space: some places get cheaper, some barriers become delays, some new edges appear. Using it is just moving through the reshaped space. Walking, swimming and flying are tools too; there are no modes.

### 3.3 A wall is a delay: the toll with a debt

"a wall is a two second delay not a wall" (X4). "a bucket is something that negates downward verticality penalty and create upward ones, with the right representation it should be natural that the bot thinks of using a water bucket above him, float, take it back, put it back higher, and repeat." (X4)

Later bounded by S32: the world must be the same on arrival. "a trapdoor can be used but it has to be put back into its state once done."

**Means:** under a kit that can remove and restore an obstacle, the obstacle is a slow medium, not a wall. Its cost is the time to cross plus the debt to restore it. A cycle that places and removes within one period (build ahead, remove behind) is a gait with its own speed. Routes bend where they enter a slow medium, as light refracts.

### 3.4 Lego and the math of composition: order matters

"it's a bunch of systems that shape the world where you can combine those system and order matters (doesn't that remind you of certain type of math?) and you have limited amount of them." (X4)

"words are just functions for each set of conditions … they can compound … they create tools together" (S91). "compound words or just forming new words all together"; a portal as one word that "allows you to travel 8 times faster and cost T to instantiate" (S46). "a word is a transformation that refines not necesarily give the answer" (S84).

"words really are crafting recipes too such as making a portal, normally we had that order dependence" (Dec 1).

**Means:** moves are words in a monoid. Two words commute when their footprints don't overlap, and order matters exactly when they do. Recurring sequences become compound words that remove search depth from every later problem. Crafting, building and moving are the same kind of object.

### 3.5 Creativity lives where one tool writes what another reads

"a few locals rules will create wonderful things" (S64). "My biggest worry is about creativity and how it could arise, stay and compound" (S64).

"run, jump into the void, place a block under your feet: trivial with the right representation" (S6).

"the less smart we have to be the better because it means the architecture is doing its job for free." (19 November)

**Means:** A can help B exactly when A writes something B reads and changes its answer. Search backward from a gap through those links (the chemists' retrosynthesis). No catalogue of tricks: the link table comes from the law itself.

### 3.6 Light cones, causal chains, worldtubes: a 4D problem

"using the "light-cone" of the player to know what it can affect but also what can affect it, this is a dynamical problem do not forget about it but also of interactions that are bidirectional." (S6)

"this is really a causal chain issue … anything the player does is updating something just like how it is though of in ES." (X2) "you have to think of the whole causal chain that matters and not the rest." (X2)

"you think in 3D not in 4D" (S90). "not a static terrain crystal." "that's not true in 4D." (Dec 1)

"arguably it's not even 4D, I'm quite unsure on the dimentionality of how the bot sees things, I think it is foveated 4D where the space is folded or stetch depending on the kit." (Dec 1)

**Means:** plan in space-time. The kit's top speed bounds what can be reached (the lower bound on T) and where a change can matter. A plan is a worldtube; it is checked once, and rechecked only when something's cone reaches it. The space is sharp near the agent and blurred far away, folded or stretched by the kit.

### 3.7 Geodesics, Fermat, light: path tracing, not pathfinding

"i say pathtracing instead of pathfinding for reason i guess" (S18). "Basically minecraft is 3D but do we really care about it? … we're caring about geodesics." (S6)

"A straight line is a geodesic and i want those to become equivalent but it is a non euclidean space so mutliple straight lines can converge onto the same destination. But also following a straight might yield not going to the destination" (Dec 2).

"Ants are interesting inspirations there manage to find the geodesics with very simple local algos." (S6) Later: "ant trail is a category error since we're thinking in 4D" (S93).

"i'm thinking of using fast multipole method in some ways not for gravity but for how block's T can change things at a distance." (S6)

**Means:** routes are rays of least time through a medium whose speed the kit sets. They go straight through uniform regions and bend at interfaces. In a non-Euclidean space several straight lines can reach the same goal, and a straight line may miss it. His caveat (26 Nov): the light that reaches us took the shortest path, but the rays that missed are invisible, so least time is not a survey of every route.

### 3.8 Water, particle, wave

"water is a bad analogy (it gets trapped)" (S39). "maybe it is better to have an analogy of a particle or a wave" (S39). "water can branch on saddle points" (S132).

**Means (the answer given and kept):** a wavefront of arrival times spreads from the goal through the medium; the agent is a particle riding a ray back down it. Decisions are only at ridges (saddles) where two ways differ by a real amount.

### 3.9 Coordinates are free; the ball of influence

"we can change them, changing coordinate system does not change the system be mindful of it." (X2)

"why are we doing a x y for heaving when we could use complex numbers? the player acts as a ball of influence not as a cube and it does so at each step" (S200).

"once again, bad implementation why would you use such a coordinate system? why diagonals only too?" (Dec 8, on an 8-direction grid)

"maybe we control in derivative directly?" (S131)

**Means:** pick the coordinates that make the law simple. Between contacts, horizontal motion is one affine map and its reach is a disc. Control lives in velocity space. The grid is only for contacts. T itself is the planner's coordinate.

### 3.10 The crystal with defects; the modulus of your best tool

"it should see a straight line and go oh i have no kit but not hungry so i get the modulus of my best tool" (S120).

"the grid is just the space ... the map is not the 3D space it is the chess pieces arrangements" (X16). Cells "are an intermediate scale representation while it should be emerging ... like how doors break it" (X16).

**Means:** under a kit, uniform ground is a crystal. A held word settles onto its periodic gait and travel there is a count. A defect is where that symmetry breaks. Thinking happens only at defects, so compute follows the terrain's complexity, never its length.

### 3.11 Momentum: a state with memory that fades

"ice helps us to go faster but has lower friction in a dynamical regime hence why we need a proper representation system" (S6). "speed fades faster than 32 ticks if you press the opposite key, like a brake" (S13).

"T is conditional on order so blocks don't have intrinsic T cost" (S91).

"We need to think in a way that makes mementum just a simple thing." (Dec 2) "well aren't we symetrical in space and time? This is a made up problem you can just infer the momentum." (Dec 2)

**Means:** every regime has drag, so motion settles onto attractors (gaits) and velocity forgets its past after a derived memory length. Closer than that length, order matters and velocity is carried in the state; farther, a place has a cost per gait. The momentum needed at a joint can be inferred backward from where you must go.

### 3.12 The slime and the corridor: effects fall out of the law

"What makes the corridor head jump acceleration possible? What about the slime jump? What about the other emergent things I mentioned?" (Dec 2)

**Means:** no special code. A bounce surface reflects vertical speed instead of zeroing it, so the same flight just lasts longer and reaches further. A low ceiling ends each jump sooner, so a boost that fires on each takeoff fires more often and the same input becomes a faster gait. The law produces them; the representation only has to not hide them.

### 3.13 Guided missile, not sniper; the SR-71

A word is "a feedback program … not a tick-by-tick recording, so small errors are pulled back onto the same exit (a guided missile, not a sniper shot)". "we can just compare with the server from time to time the same idea of guided missile as we can have perfection in the math but choose to be imperfect for faster math" (S83). "sr71 route" (S46).

"jumping on a cube does not have to be precise if after you can easily correct" (X2).

**Means:** words close the loop on what the body touches, so they tolerate error inside their width. Exactness is a choice per word: cheap math where a miss is recoverable, exact math where it isn't.

### 3.14 The thin bridge

"i'll miss the thin bridge" (S84).

**Means:** a lossy layer may only order or bound; only an exact layer decides. A far feature is kept if removing it would move a decision's bracket by more than that decision's slack, never by its size. A one-wide bridge over a chasm is kept at any distance; a field of flowers is dropped.

### 3.15 Detail up close, the big picture from afar

"given that we update often maybe a non euclidean way of seeing things where we get detail up close and big pictures from afar is what we care about" (X2). "The big issue is working at all scales in space and time." (S6)

"the multipole like idea works only when you are actually far away this is next door is wastes so much for no reasons at at all" (Dec 8). "why is their random 16 by 16?" (Dec 8)

**Means:** blur grows with distance (an opening angle), never with a fixed tile size. Next door is never blurred. Topology stays exact; geometry may be coarse.

### 3.16 Chess: we are white, the world is black

"we could learn A LOT from alphazero" (S6). "we are whites and minecraft world is blacks" (S6). Minute details sometimes matter, "like in chess" (X2).

**Means:** the world plays only where something chooses (other agents, the commander, our own execution noise). The deterministic rest is a puzzle. Transpositions, bounds, tablebases and move ordering all carry over.

### 3.17 Where I park my bike: decisions live at switches

"it's just on where i park my bike that it'll matters" (X16).

"i draw straight lines at certain nodes and then refine them, there's no set distances ... a sensed notion of entropy" (X16). "contention points ... at the edge of what i think i can do" (X16).

"My goal is to make a representation where you don't need a policy because the map is clear on where to go" (X9). "a sort of backward and forward pass but also at multiple scales at the same time" (X9).

**Means:** between two switches one word repeats and nothing is chosen. A trip's decisions count its switches and narrow places, never its length. Draw straight lines between nodes, then refine only where the margin is thin.

### 3.18 Biggest first, then smaller

"you start with the biggest one i think it breaks and then you go smallest and smallest" (S91). "i don't care where they are just if they are present first" (S120).

"breaking down the problem into smaller ones recursively is important especially as we have few words." (30 November)

**Means:** extend the longest word the kit holds toward B until it breaks. The break splits the problem, and each part is solved the same way, recursively.

### 3.19 Wiggle: slide the joint

"some elements have wiggle room more than others so can we wiggle the path as we go maybe gradient descent like?" (S94)

"the straight line is broken done and done on the gpu with the wiggle and so on helped by words." (30 November)

"if there's random obstacle can't we just wiggle and create joints?" (Dec 8)

**Means (the answer kept):** carry sets backward, choose points forward. T in whole ticks is a step function, so the polish is not a gradient: it is a local slide inside each joint's set. A joint slides when a neighbouring piece of its set has a smaller T-to-go that the upstream set can reach. One comparison per joint, no replay.

### 3.20 The boat: forward owns history, backward carries the price

"if there's a boat in front of me only forward will go through it … backward when reaching it will have to reconsider everything" (S95).

"it's an information problem more than anything, a tool in your hand could be useful later so the backward is good here to tell hey keep it for there" (S96).

On 1 December he called the phrase "The state goes forward, its price comes backward" interesting.

**Means:** the forward pass knows what actually happened (what's in hand, what moved). The backward pass carries what each part of the state is worth later, in T, and which premises a route reads. A broken premise invalidates only the sets that read it.

### 3.21 The portal is a manifold

"a nether portal is a manifold … as if it is always there but you need to do a weird path to access it" (S132). "The player could even create a nether portal it can go very far." (X2)

"a hole leading to the inside is the same as the outside when you have an enderpearl for example." (19 November)

**Means:** a wormhole is an edge not bounded by the legs' top speed. It exists once built; the weird path to it is the compound word that builds it. The kit's light cone includes every wormhole as (walk to its mouth) + toll + (from its exit).

### 3.22 Move early: you're not a carrot

"we need to take into acount that the bot moves as soon as possible which helps bounding and refine the process instead of computing for no reason you just gather more information like humans you don't just stay there like a carrot." (Dec 1)

"The thing about moving early is well you move earlier but also you get closer to your goal which allow you reduce the search space you don't have to get the end right right away the beginning and direction matters more than that little jump that's tricky but proven possible via light cone because they all overlap nicely in the region beside that thin overlap." (Dec 2)

"the bot should move instantly unless things are really hard" (S120). "it needs a cheap way to tell hey this seems hard let's take some time" (S121). "a ladder climb grants us compute to learn so much that it can improve itself real time" (S165).

**Means:** emit the first word as soon as its bracket closes; think about the rest while moving. Moving shrinks the remaining problem. Time spent inside a certified word is free compute.

### 3.23 Changing your mind

"changing your mind fast is extremely important especially when there's real players nearby" (S121). "a specific test where we keep changing the goal again and again" (S189).

**Means:** changing goal is solving again from the observed state with everything kept. Nothing goal-free is thrown away.

### 3.24 Einstein and infinities; the inverted chaotic space

"physics has often been solved that way look at Einstein and how he got unlocked when he managed to deal with infinities" (X2). "inverting the chaotic space where you find a representation such that any ∂ (in the contexts we care about) does not generate massive variations which links a bit to my error type idea." (X2)

"which extremes did we forgot to think about that could help us stress test the idea einstein style?" (19 November)

**Means:** pick a representation where one missing block doesn't blow up the answer. Test at the extremes.

### 3.25 Taleb: mistakes, ruin, the fat tail

"We can learn from Taleb because we will be in situations where we'll be able to make certain types of mistakes and characterizing them will help, there's a certain convexity to them." (S6)

"maybe at some point you'll have the added layer of snow slice grant you 1 tick, it's nothing but there's a fat tail of cummulated improvements that could yield quite a big change we should somehow be able to capture it without enumerating." (Dec 1)

**Means:** ruin is a barrier, never a price. Small effects that each save a tick are kept by their effect, not pruned by name, and captured without enumerating every item.

### 3.26 The yarn ball: generators

"You group dynamics and shapes together and you find their common generators and then make them from that a generator approach by definition nearly is like a decade reduction." (23 November) "the beginning always looks messy until all of the sudden it works" (23 November)

"we need to store the generative function of things like a ladder has a rectangle where you can use it but you float too and shift modifies it." (S6)

**Means:** store the few generators and their parameters, not their outputs. The law is a small set of composable generators plus data.

### 3.27 Learning: play, puzzles, the zone of proximal development

"we're trying to do learning and executing at the same time when they are different processes" (S85). "a system 1 vs system 2 situation" (S86). "a problem of map vs territory" (S87).

"R&D could be exibited as playing behavior that's how childs get better and test themselves instead of doing nothing" (S97). Play "could also create its own puzzles which is important and how humans learn and test" (S98). "a zone of proximal development" (S90).

"we should not learn jumps but classes of jumps and uncover the generative function … maybe you find a function and you see where it solves things" (S90). Words are "log shaped and also will be zipf's law coded … The issue to look for is whether words generalize" (S81). "they appear as needed and can dissapear they emerge" (24 November).

"forgetting, something that is important but appears rarely matters" (S88). "we want it to be antifragile" (S89), later sharpened: antifragility belongs to the layer above; the body can be sacrificed so the mind survives (section 3b). "a coupled adaptative dynamical system … you acted like it was not scary but it is" (S89).

**Means:** acting says what it knows; a failure names the bottleneck; only then search, at that joint only, and keep the result forever by its content. Learn classes (where a function solves), not instances. Rare words are kept by the need they answer, not their frequency.

### 3.28 Swarm and scale

"image a swarm of bots, what happen with time if they can modify blocks to builds in their passage? now you get it? it compounds and deforms things" (S13). "methods that scale and allow swarm behaviors and emergent properties for cheap" (S19). "I hate redundant compute and many bots would create that if done badly, it is a swarm so let's leverage that." (6 November)

"For latency and throughput we will learn from quant traders." (Dec 2)

**Means:** one field per goal serves every agent going there. Compute scales with what is new (distinct situations, goals, surprises), never with agents × steps.

---

## 3b. More of his words, from sessions that were never logged

Found by reading every message he wrote in the Claude Code, Antigravity and Codex Desktop transcripts on this PC (from 9 November) and his exported chats (4–6 November with Claude; PvP, agent harness and arena with Gemini). Each quote was checked word for word against his messages. Several of them correct sections above; those sections now say so.

### Representation and the law

- "this is not what a law is, a law is a generative structure that explains a behavior." (9 Nov) **A law is a generator that explains a behaviour, not a copy of the code that produces it.**
- "so the classes being boolean here helps a lot because booleans are damn cheap on computers, look at what words shaping how you see the world (polyglots love to say that) does to us, it compacts the world in a compounding manner, this is huge." (12 Nov) **A vocabulary compresses the world the way a language does; yes-or-no classes are the cheap unit.**
- "It needs to extract from the context the action that matters without taking the context in but still knowing the shape of the problem." (11 Nov) **A record keeps the problem's shape and drops its context.**
- "but knowing where the camera is pointing matters though many actions care about that and it, well it doesn't matter since we can change it instantly unlike momentum so now i get it" (17 Nov) **The state holds only what has memory. What can be changed instantly is an argument, chosen when used.**
- "i don't think it's quite that, a wall is a two second delay not a wall, i think we need to compact the space so that the player is one block tall maybe?" (4 Nov) **Fold the body into the space: the agent becomes a point and the terrain grows by the body's clearance.**
- "i think that a tool, maybe, i another added dimension which might sound like a curse but might be useful like how in high D there's little saddle points, our program might just be like water flowing." (15 Nov) **A tool is an extra dimension; in high dimensions saddles are rare, so the flow rarely gets stuck.**
- "So for our currency T it creates a sort of field but the thing is that this field is dependent on where you stand so that's something to consider." (2 Dec) **The T field depends on the state you stand in (velocity, kit), not only on the place** (section 5.2).
- "just a potential later issue but in minecraft you can start sprinting or moving on a block without leaving it, since i'll have that liberty so should the bot" (5 Nov) **Inputs can change anywhere, not only at joints.**
- "graphs with conditional properties for how to fight is interesting like a card game where things triggers in loop" (21 Nov) **A behaviour can be a set of conditional triggers that fire in a loop, like cards.**
- "making an image out of the voxels top down view like a general would see which would help it to make some types of decisions more easily" (Gemini chat) **Each scale of decision gets the view that suits it: a general's map.**
- "Tools and memories really are the same things, they are programs of sort." (Gemini chat)
- "why so many lines? it's two halfs of "cubes" that can move we already have all the necessary primitives for that no? Isn't the boat dismount like a horse dismount but a bit different? … Bad way of thinking it's about behaviors not names of things" (25 Nov) and "that just the same as hunger and player health. "It has 8 body parts" that's just 8 players like boxes linked. "The blocks it break" that's just a boolean." (2 Dec) **A new thing is a composition of existing primitives, classed by behaviour, never by name. Many lines for one thing means a primitive is missing.**

### Unknowns, randomness, observation

- "also we have access to the seed btw, that may help a lot and we may have underestimated it." (9 Nov) "minecraft is deterministic though no? while what you said is true if we have the random number generator we are good." (23 Nov) "Don't forget that there is no true RNG you can even guess it if you don't have access to the seed but also if you know of the game generates you can be smart about things." (1 Dec) **Randomness is a hidden generator, not noise. Known, it is certifiable; unknown, its biases still bound it.**
- "What's interesting is supposing wihtout the seed you don't know what the end islands looks like exactly but it is bounded so it still provides you context and princing and allow you to prepare to prevent ruin by having a water bucket for example as you will have to climb and might get knocked." (1 Dec) **A bounded unknown is priced: prepare against its worst bounded case.**
- "the world doesn't change that's just not true where do you get that from?" (27 Nov) **Seeing more of the world is observation, not change. Only edits and moves reopen a plan.**
- "why doesn't it simply go around things that it doesn't know? the bot should fail gracefully and continuing the work while ingnoring those singularities is one way to deal with them." (27 Nov) **Go around what isn't known; keep working on the reachable part.**
- "untrue, with a bucket there's a way out, of the sides possibly too, breaking snow blocks might yield enough snow balls to remake them, ender pearls work, and so on." (27 Nov) **A trap is judged by the tools reachable from it, not only those in hand.**
- "in minecraft there's so much things to do that impossible gaps are not real things most of the time so it would never think of such a thing and just take a longer route." (26 Nov) **With a rich kit, impossible gaps are rare; often the answer is just a longer route.**
- "we should be careful with the light analogy as the light from the source that happens to come to us has indeed taken the shortest path but it misses the ones that did not came to us. I might be mistaken here." (26 Nov) **Fermat shows only the rays that arrive** (section 3.7).
- "yeah we need to rebuild minecraft in a way that just works for us. we suppose the player is omniscient." (4 Nov) and "i'd like to converge once we worked most things out into a less information omniscient bot and more into robotics like constraints, that's the real end goal btw but step after step." (17 Nov) **Omniscient first; a body that only senses what it can is the end goal.**
- "it's a fog of war but even with a fog of war you can infer, it's like in anime where they don't show what they can do to surprise opponents when they are distracted, the unknown is a psychological tool." (Gemini chat) **Hidden state of another agent is inferred from its behaviour, and unpredictability is a tool.**

### Costs, death, edits

- "there's no real death in this game it's not game over, death is a tool until you impose some constraints for game mechanics like a fight you don't want to die so T=∞ there for death." (17 Nov) "No it has no **T = ∞**  that's not true it depends on where it respawn." (30 Nov) **Where there is a respawn, death is a transition priced in T by where it lands and what it loses. It is infinite only where the task forbids it.** (Principle 12 and section 4 now say this.)
- "there is no such thing, antifragility is a layer thing the lower layer has to die so that the higher one survives, the player's body is that layer to sacrifice the mind is persistent even if the body dies, don't make that category error." (Gemini chat) and "I don't think we're antifragile, remember what Taleb said about it and individuals vs the system." (Gemini chat) **Antifragility belongs to the layer above: the body can be sacrificed, the mind persists.**
- "yes and that's hard to deal with as it is random too so it has a price, the one to position yourself to get it back or to place it where you'll get it back or you can just leave it a block you can't take back means you can't use again but there's cost to get it back." (4 Nov) **An edit's cost is the cost of recovering it, so place it where recovery is cheap. What can't be recovered is consumed.**
- "A stone wall destroyed by hand yields nothing so this is an issue but with a silk touch pickaxe it yields stone so the is not an issue as it can place it back." (5 Nov) **Whether a debt can be paid depends on the tool that made it.**
- "i'm unsure here honnestly it's a matter or amortization and resource management where you don't have the input in how much resource you're going to get" (4 Nov) **A consumable's price is an amortization over uses not yet known.**
- "the minecraft map doesn't change fast but it is big and you change more often your inventory with combinatorial explosion of possibilities so those things creates certain bottlenecks." (5 Nov) **Terrain is big and slow; the kit is small, fast and combinatorial. The kit is the bottleneck.**

### Compute and efficiency

- "we need to look at where our idiot index is highest biased by how often the thing is used and fundamental it is." (12 Nov) "But before we're really trading the compute vs lookup we need to dissolve the idiot index." (17 Nov) **Measure cost against its physical floor, weighted by use and how fundamental it is; dissolve that gap before trading compute for lookup.**
- "otherwise we'll do some cache dance for no reason and not using the generative functions and it's just worse in so many aspects, von neumann bottleneck is no joke." (14 Nov) **Moving data costs more than computing it from the generator.**
- "the server will no matter what compute all of those things we're just getting ahead so might as well leverage that already done computation." (12 Nov) **The world computes its own outcomes anyway: use them.**
- "i think what we know should influence and shape how we look at things because otherwise it's a waste of refining how to look at things too, a strategy that is better than everything else just says that you don't want to look at worse strategies supposing that you properly defined where it is better." (12 Nov) **Where a strategy dominates, don't look at worse ones.**
- "yeah you always move the complexity never remove it but you can break down complexity in a way that it is easier to manage in shapes where it becomes easy." (Gemini chat) **Complexity is moved, never removed** (principle 6).
- "I say i hate numbers but it's more that i hate static numbers driving dynamical systems, the position of a bridge is fine." (Gemini chat) (principle 10)
- "this might not be the way though once we have many bots, and even then better of getting it right right away than having to do that. I think we're still dumb so we should not bring big guns too fast. Constraint is important." (26 Nov) **Hardware doesn't fix a wrong mechanism; design under constraint first.**
- "maybe the resulting space will be weird and need weird tools like octonions or whatever there's so much powerful math that just does not pop in the head but would be extremely good" (16 Nov)
- "I like to think with the lens of a polymath, there's many fields that are better than others at doing the same things just with different vocabulary because they have harsher constraints with more skin in the game." (10 Nov) **Borrow from the field with the harshest constraints on the same mechanism.**
- "this is bad thinking there no void when it starts blocks are trivial to walk onto and requires little compute which works inside the 20ms budget by orders of magnitude." (2 Dec) **The first move is always cheap** (closes open question 4).

### Learning

- "i think learning should be where entropy is highest you can feel when you're doing something bad i think" (24 Nov) **Learn where surprise is highest.**
- "What I want with learning is to create its own vocabulary that compounds instead of random tasteless brute force search and memorization." (2 Dec) **Learning makes a vocabulary that compounds, not a memory of searched cases.**
- "what we don't remember words between sessions? so we're never testing the learning long term" (27 Nov) **Learning is tested across restarts.**
- "we could mine words in advance a bit to be fair in a real minecraft world and not superflat to populate and then compare." (26 Nov) and "yes like in ultralearning we need to train like the test will be" (Gemini chat) **Train and judge on the distribution you'll meet, in the same currency.**
- "Prediction and compression are intelligence" (Gemini chat)
- "Mmmmmmm so an AI trained on its proprioception and system 1 thinking so that it can do system 2 thinking offloading what's mechanical in favor of the more creative medium long term planing." (Gemini chat) and "mmm layer 1 having veto is very interesting and smart just like how humans operate. the map is not the territory but it is a damn useful tool which is why you want fast reflexes from the layer that has all the informations." (Gemini chat) **The body's mechanics go to a fast layer with a veto; the slow layer plans.**
- "yes i like that shifting over time because an artist to get better has train train his hands and eyes, the better you draw the better you get at seeing what is bad so the micro gets bigger as you incorporate those smaller details into something that's intuitive." (Gemini chat) **With skill, the unit of perception grows.**
- "Basically a tick is when things are updated against a ground truth, 50ms by 50ms which is very long in computer time, you enter an input and roughly a tick later you get an update on how it happened in game so between those ticks you are a simulacra of some sort running on your own mental model of the world" (Gemini chat) **Between checks the agent runs its own model; time is counted in comparisons.**
- "there's the protean forge that i named it is a trainer that is blind to the trainee to solve those kinds of attractors." (Gemini chat) **The generator of new situations is blind to the learner.**
- "for self-play too YOU are the shifting board, as you learn more you knowledge expands fractally within itself." (Gemini chat)
- "I think personality is a fitness match to your dispositions in a dynamical system that find local maxima and that's why adults don't change that much because the energy to change out of that good local maxima is too high to really get out of it." (Gemini chat) **A settled behaviour is a basin; leaving it costs energy.**

### Many agents

- "the goal is basically to reduce the T total spent on a whole map on which a swarm is operating" (17 Nov) **For a swarm, the objective is total T over the map.**
- "there's one issue with picking up the fastest building spot and that is that you can create voids so it's more holistic than that" (5 Nov) **Greedy local picks can make holes in the whole.**
- "a central brain is a central information storage not necessarily a central way of acting, centralizing knowledge is like the web and then based on your unique circumstances you take action, it limits data duplication and improves knowledge of the whole swarm." (Gemini chat) **Shared knowledge, local action.**
- "for the swarm you're thinking way too much at the bots level rather than the needs level which is your issue, i think you don't have the whole context somehow but the way bots move and act should be emergent on price and needs not the other way around." (Gemini chat) **Movement emerges from prices and needs.**
- "eusocial have their limit, they don't improve like human civilization does, eusocial in system 1 human in system 2 might be an interesting combination that's not common." (Gemini chat)
- "they are real bots far away too right? they are subjegated to the same physics and all right?" (19 Nov) **A far agent follows the same law; only its representation is cheaper.**
- "Yes multiple systems is what breaks out of things, it's about non consensus as it averages out things but about maybe who scream the loudest but it shall have skin in the game or penalty." (Gemini chat) **A voice weighs by its skin in the game, not by averaging.**
- "treating humans as something special will help we don't have to do the crystal defect to humans they are sort of singularities" (Gemini chat) **Agents that choose are singularities, not defects.**
- "faints can also be used to gain information about their kit too." (Gemini chat) **A probe reveals a kit, and a fully predictable response is a weakness.**
- "we want the bot to want to win and hate to loose, cowardice is actually a good trait when you think of it, a very good one, at a civilization scale it has bad n-order consequences hence why it is encoded in the DNA and in the culture." (Gemini chat)

### Judging and working

- "for testing more complicated things we could just have me go from A to B and record the time it took me for grounding in T not in method." (4 Nov) and "the goal being to gather what a human can do and hopefully surpass it but human is the minimum threashold" (5 Nov) **A human run is the floor, judged in T, not in method.**
- "what's interesting with our architecture is that we could literally create a ranking of the hardest maneuvers in the game in terms of error margin, not that it would be the hardest for a human though." (17 Nov) **Difficulty is a word's width.**
- "One thing we could do is limit the velocities and number of input possible for the bot monitored on what i'm able to do something like that so that it doesn't look superhuman too much" (5 Nov)
- "it doesn't mean anything if it has to rewarm at each new command that's not warming up that's just doing the thing you now measure the real time and don't lie this time" (17 Nov) **Time from the command, every time.**
- "actually this is quite important, yes the engine we're making is meant to run faster but the server is not which makes things slower and worsen the feedback loop, everything we do should improve the feedback loop one way or the other" (5 Nov)
- "cathedral for the law and the representation, which everything rests on, and the SpaceX loop for everything built on them." (5 Nov)
- "Your UI is also bad as it doesn't show the space shape and transformed as the algo is doing, the algo shapes the space based on its vocabulary." (8 Dec) and "i don't even understand what's going on with our algo it just traces the thing and is done where's the search your feedback is bad." (8 Dec) **Show the space being reshaped and the loop's own steps, not just the finished line.**
- "the personality of the LLMs would reflect better that way rather than just luck of timing." (21 Nov) **Let the world's clock absorb thinking latency, so skill, not timing luck, decides.**

---

## 3c. The PvP chat, the harness chat, and the message that sent them to Neon

On 1 December he gave Antigravity (Neon) two of his Gemini chats, "Minecraft PvP AI Strategy Analysis (2)" and "Antifragile LLM Agent Harness Architecture", in one message. That message and the ideas from both chats that carry over to the algorithm are below. Ideas already in 3b are not repeated.

### The message to Neon (1 December)

- "So your job is more of allowing such a long run that's combinatorially expensive if done poorly possible, reducing wasted compute by good constraints and contextual thinking." **Make a long, combinatorial run possible through constraints and context.**
- "What makes a dragon run hard? How can we be smart about reducing the space of possiblities drastically? There's multiple dynamics and scales to think about and thinking at all scales as part of the solution." **Shrink the space of possibilities at every scale at once.**
- "You're thinking too much like a human."
- "we could store the seed plus the delta of what players changed that's especially important for the 1B bot server." **The world is its generator plus the edits.**

### Fighting is the same problem: T, light cones, words

- "PvP is like chess to me, turn based every 50ms, I think I could solve it without AI training by following the principles I already have in T, everything has a T cost and your goal is to reduce it simple as that so many things would be emergent such as backing up to not take a hit and building to get the high ground" **One currency makes behaviour emerge: stepping back and taking the high ground are just lower T.**
- ""Don't predict what the opponent will do. Compute the wavefront of everything they could do." yes this is planned, what they can do is limited and bounded it's the light cone idea that i want to leverage to limit useless compute." **Another agent is its bounded light cone, not a prediction.**
- "Light cone is conditional and bounded of course, even a bow in a player's has a light cone that's limited especially when you think in 4D which the bot excels at." **A tool in another agent's hand reshapes its cone, conditionally.**
- "YES it's like training on a board game we compressed time and actions that you can play like cards instead of describing the card each time and it compose well and adapts well to the situation." **Words are cards: compressed time and action, played by name, composing.**
- "We should not be too designed in the lower layers in a rigid way otherwise it would stifle creativity but still being able to offload the intellect to something mechanical."
- "Basically like Naval luck is creating so getting with a good kit into a favorable situation is how you create it so that the rest becomes mechanical or like the punic wars where you board their ships." **Create the situation in which the rest is mechanical.**
- "War is messy and unfair, when i play in games i take all the unfair fights or make them so."
- "i think that it shows that the multi-layer approach matters, right representation, bounding, certificates so the light cones of possibilities is where it will most useful in fighting it reduces the problem space by a lot and constant certificate breaking just means that you don't foresee as much in the future" **Where certificates break constantly, the horizon is just shorter; the mechanism is the same.**

### Search and time

- "why would i use a 50ms loop? that's too long no? yes a tick is 50ms but can't we compress time for a better feedback loop? if you can't even get a shallow search right there's no reason to get deep." **Get the shallow case right before the deep one.**
- "I'm looking to have a model that things in different time horizons at macro, meso and micro levels for better planing."
- "yes you can't do random forward predictions like a lunatic to learn you need backward too" **Forward alone is blind; backward is needed.**
- "The bot must not freeze that is important." and "Sun Tzu no golden bridge, I don’t want a wussy warrior." (on a filter that forbids every action with any tail risk) **A rule that leaves an empty set of actions is wrong; never freeze.**
- "sounds like a lot, trying to do too many things at the same time instead of studying the micro to understand the macro" **Study the micro to understand the macro.**

### Dynamics, cycles, ruin

- "you fail too to notice the dynamic of the red queen effect and also the the terrain itself is changing so yes a cycle but more DNA shaped than circular." **When the terrain changes too, cycles become spirals.**
- "Avoiding ruin is possible only when someone doesn't want your ass, I bet Taleb talks on it but even then it is more fine-grained than that." **Ruin can be avoided only up to what an adversary allows.**
- "it’s not quite that though it’s about how the server creates those perturbation things don't move randomly like that" **Perturbations come from the world's own rules, not from random noise.**
- "Very fair point one line in the supply chain is fragile." **In a (max, +) chain, the slowest link sets the time; a fat-tailed delay on one link dominates.**
- "we have many tensions but they are solved by mapping the incentives and dynamics and n-order effects and compounding"
- "I'm also thinking of power laws, they emerge out of coupled dynamics." and "You don't want the chatter but you also want communication that's efficient." (on layers running at different rates, like the brain's octaves)

### Learning

- "learning should happen at the highest surprise because it is indicative at a failure in prediction and therefore intelligence, i think the learning signal is as simple as that, maybe there's other signals though." **Surprise is a failed prediction; learn there.**
- "Maybe we could have trickled down learning and bottom-up learning at the same time somehow where all the layers can shift so that with time they are complementary to each others fulfilling the right roles at the right layers in a complementary and even compounding manner." **Top-down and bottom-up learning at once, with layers that shift.**
- "One thing that is important is not to forget nor to regress because the constraints get too easy or too hard so that you don't learn so a zone of proximal development but then this has issues, you need to always be able to learn no matter the situation otherwise you're fragile, minecraft is sandbox so you can always focus on one aspect rather than trying to understand the intricate dynamics, so basically focusing on the bottleneck of what it could unlock you the most that you can learn fast" **Always be able to learn: in a sandbox, isolate the aspect that unlocks the most and is fast to learn.**
- "Why multiple exploiters? i think one entity is enough like alphazero, alphazero is a master class in terms of principles" and "we need to remove as much as possible, Elon's loop but once we understand the problem."
- "knowledge should compound that's fundamental to learning and words help."
- "Yeah words and our overall approach seem to be complementary with this training idea rather than trying to fight the base" and "This is kinda like an LLM except it creates its own language I guess." **The word store is a language the agent writes for itself.**
- "wow we did not do inversion thinking and via negativa we should do that on this project."
- "the best idea contextually speaking wins, simple as that."

### Many agents

- "no because they share information." (to twelve bots rushing the same need) and "no you think too much in terms of individuals instead of a system that's not how it works." (to "no one goes first") **Shared information removes the herd; the system acts, not the individuals.**
- "it's why there's tropical algebra (min and max plus they are both useful for different things) in the project."
- "a general does not micro manage" and "once they take a decision the battle has already changed, stale before arrival" **Each layer decides at its own speed; a slow layer sets direction, never steps.**

### The harness chat: knowledge, layers, tools

- "Whatever doesn't need the intelligence of the LLM needs to become a tool just like how path finding is now just a go to B a single word." **Whatever doesn't need thought becomes one word.**
- "Knowledge in the brain i believe is stored like a wiki but hypergraph like. But also there's some sort of progressive summarization and forgetting. The structure moves with time there's a background process that pulls what's alike together in a high dimensional manner, categories emerging as need arise rather than made up." **Knowledge as a hypergraph, merged in the background, categories emerging from need.**
- "Knowledge decay so that it can be better compressed I believe." **Forgetting is compression.**
- "The compressed eureka can even be a tool "I learned gong-fu"." **A compressed insight becomes a word.**
- "The thing is that the modules should become tolerant or intolerant we can't hardcode that and it changes with time." **Tolerances are learned, never hardcoded.**
- "All the mechanics we care about should emerge out of the wiring of our architecture via simple things at all the layers. Nothing hardcoded."
- "an idea that biases an LLM is a program of sort, information is latent action potential. When you look locally a bit is neither a program nor information, it is the substrate of an automaton." **Information is latent action.**
- "True we do need exploration otherwise we can't get out of a landscape. We really need to be aware of our feedback and iteration loops and tiggers/thresholds."
- "humans failures are actually interesting, people with perfect memory have issues" **Perfect memory is a failure mode.**
- "the things i say are in two categories in general either more micro things or wished behaviors but mixed with questions and ideas that help me understand the problem i guess." **How to read him: a micro mechanism, or a behaviour he wishes to see emerge, mixed with questions he uses to think. A wished behaviour is a test, never a feature to code.**

---

## 4. Minecraft, translated

| In Minecraft | In any world |
|---|---|
| a block and its properties | a cell with a class: how it answers the kit's verbs (move through, stand on, remove, place against) |
| "A flower is air." "unless i need to place a block and it bothers me" (S134) | classes are relative to the kit and the task, not intrinsic |
| the tick law (friction, jump, collision) | a deterministic, local, dissipative law of motion: state = position + velocity + flags |
| sprint-jumping on flat ground | a gait: a periodic word with a steady speed, (word, phase, count) |
| ice, slime, a low ceiling | a cell class that changes friction, reflects vertical speed, or shortens a cycle; the same law, a different answer |
| momentum's memory (~268 ticks on stone, derived) | the length after which velocity forgets its past; derived from the drag, never chosen |
| a bucket, a block, a ladder, a boat, a pearl, a pickaxe, a potion | a tool: a law input you carry (water, floor, climbable surface, fall-immune surface, teleporter, the power to delete a class at a rate, a different body) |
| a portal, an ender pearl | a wormhole: an edge not bounded by the legs' top speed, with a toll and, for a portal, a build cost |
| breaking a wall and putting it back | a toll with a debt: crossing cost plus the cost of restoring |
| a cliff | a one-way edge |
| lava, the void, losing an item for good | ruin: a barrier, never a price |
| death with a respawn | a transition priced in T by where it lands and what it loses; infinite only where the task forbids it |
| chunks, 16³ sections | storage addresses for the world, never units of planning |
| the server | nature and the judge: the reference that decides whether a plan works |
| other players, mobs | wildcards with light cones; mobs are precomputed law |

---

## 5. The algorithm (as approved before 24 November, in general terms)

### 5.1 Four folds remove the raw problem's dimensions

| Fold | His words | Removes |
|---|---|---|
| translation over uniform ground | "i get the modulus of my best tool" (S120) | position: a gait is (word, phase, count) |
| dissipation: every regime has drag | "i think the regimes should fall out of hand" (S40) | velocity, beyond momentum's memory |
| events: one small rule between contacts | "ticks are just an execution layer" (S118) | time steps |
| kit classes: a cell is its answers to the kit's verbs | "A flower is air." (S134) | the cell alphabet |

### 5.2 The objects

- **Word:** a feedback program run from a start class until an exit event. Its signature: start and exit class, cost in T, width (how far the start may be off and still reach the same exit), footprint (cells read and written), resources used and produced, obligations (edits still to undo). Words chain when one's exit class matches the next one's start class. Recurring sequences become compound words. Stored as generators.
- **Zone:** the extent over which one word's certificate holds, found by one corridor query from where the agent is toward where it goes. **Never a partition drawn in advance** (S132: "they should arise based of needs, some regions are more compressible than others").
- **Joint** (the node): where one word may end and another begin: **an event of the law at a face.** Lips, landings, class boundaries, a wormhole's mouth, the cell an edit would change. The standable cell is not a node (S91: "blocks don't have intrinsic T cost").
- **Set** (what a joint holds): the arriving states from which a known sentence reaches the target. Keyed by the exact arriving state, except the one coordinate a held word leaves free. Stored as **families** (an interval of that free coordinate), cut into **pieces** where the word's swept body crosses a face between cells of different class, with **points** (where the word clamps the coordinate to a face) and **holds** (where contact holds the body). Each piece carries its T, its next word, its premises (what it reads) and the prices of what is in hand.
- **Edge:** a word between two joints, with T as a step function of the entry piece.
- **Site:** joints closer together than momentum's memory. It hands upward one portal table (entry class → exit class, T), shared by content hash. A plain has no sites.
- **Label:** a joint's T to and from a few hubs, goal-free. Two labels answer a far query in one merged sweep.
- **Field:** T-to-go on joints for one goal, shared by every agent going there. It is stored on sets (arriving states), not on places: "this field is dependent on where you stand" (2 Dec). Every field computed is kept as a landmark that tightens the bounds of later queries to other goals.

### 5.3 The one loop

```
solve(from, to, kit, deadline):
  1. bracket   LB from the kit's light cone; UB from what is known.
  2. closed?   If no narrowing can change the next word, emit it.
  3. extend    The biggest word the kit holds; one presence query over its
               worldtube gives its count and the first exception.
  4. cut       The exception's joints split the problem; each part is solve().
  5. compose   Sets come backward in min-plus; the point goes forward.
  6. allocate  Think where it can change the decision due soonest.
```

- **Step 1 is the hardness signal.** A closed bracket means go.
- **Step 3 is presence first and biggest first.** On a plain the word breaks at B; on a course, at the first lip.
- **Step 4 runs segments in parallel.** Parts depend on the sets at their ends, not on single states.
- **Moving at once.** The first word is emitted when its own bracket closes. The rest is thought while the body moves, and each committed prefix ends at a joint with a certified way on.
- **The slide.** Candidates are compared loosely by brackets first; only the best is tightened. A joint slides when a neighbouring piece of its set has a smaller T-to-go that the upstream set can reach. One comparison, no replay.
- **Changing your mind** is `solve` from the observed state; nothing goal-free is dropped.
- **A worldtube is checked once,** when its certificate is made; the world judges afterwards.
- **Acting still searches, over words and joints:** extend, cut, compose and slide are the search, and they must be visible (8 Dec: "it just traces the thing and is done where's the search").
- **No A\* in acting.** Inside a zone the answer is a closed form. Across known joints, two labels merged. At a new site, one backward wave over that site's joints, run once per goal and kept. Search over exact states belongs to learning, at one joint, for that joint's pattern only.

### 5.4 The kit, folded in (no search code per tool)

- **A tool is a law input you carry.** It is released within reach or on oneself, and lasts until undone, so restoration is an obligation tied to a place.
- **Its value lies downstream:** a placement is judged by how much it lowers T where it is applied, never by distance to the goal.
- **It deforms the light cone.** The cone is the least over legs at their top speed, each wormhole as (to its mouth) + toll + (from its exit), and each carried gait at its own top speed. A bound that assumes no item is false for a kit that holds one.
- **At a distance it's the same thing:** a tool in another agent's hand, or a feature in the world, is the same input at a price (zero in hand, the carrier's T, or the walk to it). Tools, cooperation, logistics and terrain are one concept.
- **Edits are tolls with a debt.** Edits whose undo closes inside the gait's period are gaits; the rest are debts in a ledger.

### 5.5 Far away: one rule

- **Far in T is blurry by right.** Least-time paths are stationary (Fermat), so being wrong about where a far detail sits costs second order. Cells grow in proportion to distance (an opening angle), never a fixed tile.
- **Topology exact, geometry coarse.** A far cell says exactly which faces connect and which way.
- **What the blur keeps:** a feature whose removal would move a bracket by more than the slack of the decision it feeds. By effect on T, never size. No number of ours is in the rule.
- **The multipole in the form min-plus allows:** a cluster of joints seen from far is one source (its least offset plus the distance to its centre, wrong by at most its radius). Near, it is opened.
- **A region's content is a hull, never an average:** the convex hull of the gait velocities per kit is its lower bound; a witnessed chain is its upper bound. Open regions need no table: rays go straight and bend at interfaces.

### 5.6 Learning: one queue, one operation, one record

Learning opens where no set arrives or a bracket stays open: search in the law, one joint pattern at a time, kept by content key, never searched again. Its budget is the free compute inside certified words. A record is **found, forbidden, searched or refused**; "not found" never means impossible.

### 5.7 The math

| Math | Its job |
|---|---|
| (min, +), Bellman | routes and fields; exact over whole time steps |
| (max, +) | synchronization: a step starts when the last thing it waits for is done (two hands, building, cooperation) |
| footprints (Bernstein, trace monoids) | what commutes: reuse, local repair |
| merging by equal futures (Nerode) | states the law treats alike are one |
| bounds: the light cone, admissibility | prune only by proof |
| events (kinetic data structures) | time advances when a certificate breaks |
| persistence (Edelsbrunner et al.) | which far features survive the blur |

**The causal hypergraph** (Dec 1, his "i want the causal hypergraphs", Dec 8) is this table in one object: (min, +) over choices, (max, +) over prerequisites that must all be done, and a ledger so a debt can't be left unpaid or counted twice.

---

## 6. Kept from 24 November

These were real improvements, and he pushed for them:
- words are coordinate-free, recursive and composed, and they appear and disappear by use (Zipf);
- "just certify the best one" (24 November): one certification, for the winner only.

What 24 November replaced and this document restores: the joint as an event at a face, the set, the cut and the compose. Nothing measured them failing; the code they described was a stub.

---

## 7. Open questions (research, not implementation)

1. **The slide across sides.** An elastic band can tighten around the wrong side of an obstacle. Does the cut place joints on both sides of a defect, so both ways around exist as candidates and the brackets choose? Write it down before building.
2. **Sets in practice.** How compact are families and pieces when arrivals fragment?
3. **The persistence test.** How cheaply can "would removing this move a bracket beyond its slack" be decided?
4. ~~**No safe prefix.**~~ Closed by his own words: "this is bad thinking there no void when it starts blocks are trivial to walk onto and requires little compute" (2 Dec). The first move is always cheap.
5. **Validity across goals and kits.** Which records stay valid when the goal or the kit changes?
6. **The hypergraph's growth.** Shared resources and interacting prerequisites without combinatorial explosion.

An honest "unsolved" from the mechanism is worth more than a route quietly produced by another search.

---

## 8. A ladder of simple cases

Each case adds one idea. Before code, write the trace by hand: the bracket, the word that extends, where it cuts, which joints appear, which sets flow back, where the slide moves. If the trace can't be written without inventing something, that's a hole to fill here first. The judge counts the loop's own steps (extend, cut, compose, slide) and has a reference answer computed independently.

1. **Empty plane, continuous coordinates, unit speed.** One extend closes the bracket. Compute: one query.
2. **One convex obstacle.** One cut, joints on both sides, two candidates, the brackets choose.
3. **One concave obstacle (a U).** The trap: the straight word cuts inside the U. The ways out must appear as joints, not as a flood.
4. **Two interacting obstacles.** Do the parts compose?
5. **A slow medium.** A region at half speed: the route refracts at its border (Fermat). No new code.
6. **A tool that changes a class.** The kit can cross a wall at a toll with a debt: the wall becomes a slow medium. No new code.
7. **Momentum.** A dissipative point mass: velocity in the state, a memory length derived from the drag. Gaits appear on their own.
8. **A one-way edge** (a cliff) and **a bounce surface** (reflects instead of stopping).
9. **A wormhole.** Two mouths; the light cone bends.
10. **The goal changes mid-trip.** Nothing goal-free is dropped.
11. **Far away.** The same obstacles a thousand times further: the blur keeps a thin bridge and drops clutter.
12. **Two hands.** A gate that opens while the body walks: (max, +).

---

## 9. Contradictions, kept side by side

| Topic | One statement | The other |
|---|---|---|
| Cartesian space | "maybe 3D cartesian is not the best representation system" (S6) | "But cartesian might be best, i'm just going full first principle to not miss paradigm shifts moments." (X2) |
| Simulate or not | "run minecraft literally but 100x faster to predict the future" (S6) | "The best compute is no compute." (X2) |
| Discrete or continuous | "it's blocks" (X2) | "we might even be better of to think of minecraft as continuous who knows" (X2) |
| Editing to get around | "a wall is a two second delay not a wall" (X4) | "Basically don't modify the world to get around" (S13). Settled (S32): the world must be the same on arrival |
| Ants | "Ants are interesting inspirations" (S6) | "ant trail is a category error since we're thinking in 4D" (S93) |
| Water | "water can branch on saddle points" (S132) | "water is a bad analogy (it gets trapped)" (S39) |
