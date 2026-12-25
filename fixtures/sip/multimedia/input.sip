INVITE sip:callee@example.invalid SIP/2.0
v: SIP/2.0/UDP one.invalid;branch=z9hG4bK-first
Via: SIP/2.0/UDP two.invalid;branch=z9hG4bK-second
f: "Test;tag=wrong" <sip:caller@example.invalid>;tag=local
t: <sip:callee@example.invalid>;tag=remote
i: sample@example.invalid
CSeq: 1 INVITE
c: Application/SDP; charset=UTF-8
l: 253

v=0
o=test 1 1 IN IP4 media.invalid
s=合成会话
c=IN IP4 media.invalid
t=0 0
a=x-test:session
m=audio 4000 RTP/AVP 0 8
a=rtpmap:0 PCMU/8000
a=x-test:first
a=x-test:second
m=video 0 RTP/AVP 96
c=IN IP4 video.invalid
a=rtpmap:96 VP8/90000
SIP/2.0 200 OK
Call-ID: sample@example.invalid
CSeq: 1 INVITE
Content-Length: 0

