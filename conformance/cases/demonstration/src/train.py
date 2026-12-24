import random

import helper

rows = open("data/today.csv").read().splitlines()
random.shuffle(rows)
open("model.bin", "w").write(helper.weight(rows))
