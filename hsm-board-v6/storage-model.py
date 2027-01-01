#!/usr/bin/env python3
"""Checks the rules in storage.md on a small model: power cuts, dead memories and memories that come and go.

It tries every case up to a few changes long. It models the order of steps, not flash, cryptography or the real firmware.
The secure chip's own step is taken as all or nothing, which is still to be proven on a real one (se052f-state.md)."""
import itertools

NAMES = ('flash', 'A', 'B')


class Cut(Exception):
    pass


class Box:
    """A state is a tuple of changes, so its length is its number and the tuple stands for its hash."""

    def __init__(self, rules):
        self.copy, self.chip, self.rules, self.left = [()] * 3, (), rules, None

    def step(self):
        if self.left is not None:
            if self.left == 0:
                raise Cut
            self.left -= 1

    def write(self, i, state):
        self.step()
        self.copy[i] = state

    def raise_chip(self, state):
        self.step()
        self.chip = state

    def start(self, there):
        """The state the box opens, or None if it refuses. `there`: memories that answer."""
        good = [i for i in there if self.copy[i] == self.chip]
        ahead = [i for i in there if len(self.copy[i]) == len(self.chip) + 1 and self.copy[i][:-1] == self.chip]
        if ahead:
            new = self.copy[ahead[0]]
            for i in there:
                if self.copy[i] != new:
                    self.write(i, new)
            self.raise_chip(new)
        elif good:
            for i in there:
                if self.copy[i] != self.chip:
                    self.write(i, self.chip)
        else:
            return None
        return self.chip

    def change(self, there, what):
        new = self.chip + (what,)
        if self.rules == 'chip first':
            self.raise_chip(new)
        for i in there:
            self.write(i, new)
        if self.rules != 'chip first':
            self.raise_chip(new)


def store(rules):
    """Each round: some memories answer, the box starts and makes a change, cut at any step. Then any two memories die."""
    sets = [c for n in (1, 2, 3) for c in itertools.combinations(range(3), n)]
    cases = bad = 0
    for rounds in itertools.product(itertools.product(sets, (*range(9), None)), repeat=2):
        box, done, last = Box(rules), (), (0, 1, 2)     # `last`: who was there at the last confirmed change
        flying = [()]
        for n, (there, cut) in enumerate(rounds):
            box.left = cut
            try:
                if box.start(there) is None:
                    continue
                done, last = box.chip, there
                flying = [done, done + (n,)]
                box.change(there, n)
                done, last = box.chip, there
                flying = [done]
            except Cut:
                done = box.chip if len(box.chip) > len(done) else done
        box.left = None
        for alive in sets:
            b = Box(rules)
            b.copy, b.chip = list(box.copy), box.chip
            opened = b.start(alive)
            cases += 1
            if opened is None:
                wrong = bool(set(alive) & set(last))    # refusing is right only if every copy left missed a change
            else:
                wrong = opened[:len(done)] != done      # a confirmed change is missing
            bad += wrong
    return cases, bad


def firmware(order):
    """Installing version 2 over 1, cut at any step, then any two memories die: does a copy that may start remain?"""
    cases = bad = 0
    for cut in range(len(order) + 1):
        have, lowest = {n: 1 for n in NAMES}, 1
        for s in order[:cut]:
            if s == 'lowest version':
                lowest = 2
            else:
                have[s] = 2
        for alive in NAMES:
            cases += 1
            bad += have[alive] < lowest
        if 0 < cut:                                     # the step that was cut left its copy unreadable
            torn = order[cut - 1]
            if torn in have:
                cases += 1
                bad += not any(v >= lowest for n, v in have.items() if n != torn)
    return cases, bad


if __name__ == '__main__':
    c, b = store('storage.md')
    print(f'key store: {c} cases, {b} wrong')
    assert b == 0
    c, w = store('chip first')
    print(f'the same with the secure chip raised first: {w} of {c} wrong, as it should be')
    assert w > 0
    c, b = firmware(('A', 'B', 'flash', 'lowest version'))
    print(f'firmware update: {c} cases, {b} wrong')
    assert b == 0
    c, w = firmware(('lowest version', 'A', 'B', 'flash'))
    print(f'the same with the lowest version raised first: {w} of {c} wrong, as it should be')
    assert w > 0
