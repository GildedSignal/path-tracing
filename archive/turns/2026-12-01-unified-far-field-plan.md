# Verbatim turns — Unified planner, far-field medium & regression gate (2026-12-01)

> alright so gpt is out of context now your goal is to merge things. it did not had the time to do any far field thing so you'll have to do it as for now the bot stuggles to any reasonable lenght and is too slow even on the shortest lengths

> explain me the state, why there's issues, the scaling, what could be improved and so on. i want to understand why it takes so long to think and breaks at longer destinations

> "right now is three separate searches (FarField Dijkstra, TopoField Dijkstra, and a 480k-tick raw-tick A* in Phase B) plus an unbounded joint::jump sweep glued together with fallbacks, running synchronously while the bot stands still — and four chunk-sync bugs in bot/ + resident.rs that explain the false "no data in this chunk" stops." what in the world i keep asking to read the doc for a reason. I've asked like five times no dijkstra.
>
> Ok explain to me with no prose no bs what the full loop is like the real one no made up glued art project

> the loop doesn't have necessarily have to be from the doc it may be wrong of course.also what you learned today may help.
>
> What is a gait? do we really need to think like that now that we have the modes being a thing? is a gait another name for a cycle/a word that repeats?
>
> Is there actually good things that we have in the algo that's better than the doc?
>
> We need something that's extremely synergistic and removes useless work like there's no sunday.
>
> so our joints given the dynamical nature of the system work properly because we have the right representation right? it seems to not have been an issue here.
>
> do we have busy work?
>
> Where is the wiggle?
>
> Where is the gpu to work on the broken down problem?
>
> Do we do forward backward recursively? would that help?
>
> Does the learning even work at all? We keep wiping clear this poor bot's mind i only learned that recently.
>
> Is there things that got lost for no reason based of the transcipts?
>
> Can we leverage hypergraph more?
>
> It's not because the code differs from the plan that it is bad, the map might even be different in different work trees.
>
> Do we have the collection of tests always having to be passed to make sure that no regression is observed? The goal at the start of this project was to have that to never regress in any way or notice it at least.

> /plan create an implementation plan for how to fix the algo that cannot not be followed unless we gather better evidence

> proceed with the plan

> allow me to test on minecraft with the bot on spiral right now

> i see no window

> you lunch it that's your job

> it doesn't even work

> ok i tested the bot, it is faster and goes a bit longer but still underwhelming, analyse the failures it regressed at the slime jump too

> so those are easy fixes due to minor bugs rather than the implementation is bad or is there symptoms of something deeper?
>
> "candidate_aims, bad_turn, wall_grind_ticks, cold_cap=240k):" what even are those things? don't say we when i never talked about those bandaids.
>
> "Local parkour (PhaseB) is still coarse-yaw open-loop search, not a dynamical trajectory solver." help me understand the issue in terms of principles and dynamics but also constraints and the scale at which things happen.
>
>  "The far-field graph (medium.rs) is hand-coded static geometry instead of state-aware reachability from law." seriously? why is that even the case, i think things that are too big make you lazy. all the things you talk about are things already known and said to be bad. 
>
> yeah learning is just bad i'll need to think about it.
>
> ok so for now solve the easy bugs then we'll discuss the rest
