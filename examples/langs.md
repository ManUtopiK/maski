# Languages

One task per language mask can run, to check how the preview highlights code
blocks. Every task only prints, but needs its interpreter installed.

## bash
> Bash with variables, a loop and a comment

~~~bash
# greet everyone
for name in alice bob; do
  echo "hello $name" | tr a-z A-Z
done
~~~

## python
> Python

~~~python
import json
def main(n: int) -> None:
    print(json.dumps({"n": n * 2}))  # double it
main(21)
~~~

## js
> JavaScript

~~~js
const xs = [1, 2, 3].map((x) => x ** 2);
console.log(`squares: ${xs.join(", ")}`);
~~~

## ruby
> Ruby

~~~ruby
%w[a b c].each_with_index { |s, i| puts "#{i}: #{s}" }
~~~

## lua
> Lua

~~~lua
local t = { 1, 2, 3 }
for _, v in ipairs(t) do print(v * 10) end
~~~

## php
> PHP

~~~php
$xs = array_map(fn($x) => $x + 1, [1, 2, 3]);
echo implode(",", $xs), "\n";
~~~

## fish
> fish, expected without colors

~~~fish
set -l name world
echo "hello $name"
~~~

## long
> A line wider than the pane, to check truncation

~~~sh
echo "this is a deliberately very long line that should get truncated at the right edge of the preview pane without breaking colors or the frame"
~~~
