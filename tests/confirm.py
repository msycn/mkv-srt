import pexpect, sys
p = pexpect.spawn(sys.argv[1], [sys.argv[2]], encoding='utf-8',timeout=30)
for reply in sys.argv[3:]:
    p.expect_exact('(y/N)')
    print(p.before)
    p.sendline(reply)
p.expect(pexpect.EOF)
print(p.before)
p.close()
assert p.exitstatus == 0
