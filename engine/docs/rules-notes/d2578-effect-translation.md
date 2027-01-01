# D-2578. Translating nested effect records

A trigger can grant a cast trigger whose instruction grants an entry
trigger. All those translations can be live when the compiler reaches
the last effect. The unoptimized compiler exhausted an 8 MiB stack on
such a chain, including when the right outcome was a rejected script.

Keep the ordered API match in `Tx::effect`. Its guards sometimes read
parameters and its suffix checks unused fields, applies conditions,
handles costs and finishes the chain. Each mechanic takes the same
record reader and chain. The draw, mill and life cases distinguish a
complete instruction from one still subject to the common suffix.

Return an optional effect from each arm and propagate failure once
after the match. Propagating in every arm made the unoptimized build
reserve space for hundreds of intermediate results on each call.
The regression compiles a three-trigger example on a bounded stack.
This changes neither the accepted script language nor gameplay.
