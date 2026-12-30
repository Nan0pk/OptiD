# Recordings

Each `.txt` file here is one check, saved with `--record`. Each `.expected` file
is the right answer for it. A test replays every pair, so adding a machine needs
no code.

The first three come from real Linux kernels started on emulated computers. They
prove the file formats and the rules, not any watts. No recording here is from a
physical machine yet.

## Add your machine

1. Record it: `./optid-run losses --seconds 60 --record my-laptop.txt`. Running
   the program itself with `sudo` adds the chip's own tables of what blocks sleep.
2. Read the file before you share it. It holds the computer's model and firmware
   version, the kernel version, its devices and drivers, and their counters. It
   leaves out network hardware addresses, serial numbers, user names, program
   names and files.
3. Write the answer: `./optid-run losses --replay my-laptop.txt --all > my-laptop.expected`
4. Read the answer against what you know about the machine. If it is wrong,
   correct the `.expected` file by hand. The test then fails until the rule is
   fixed, which makes a wrong answer the most useful one to add.
5. Put both files here, and say in the pull request what the machine is.
